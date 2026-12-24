//! Native camera options, Sekiro 1.06. No GFX or FMG files are replaced.
use crate::{
    core::{RealignCfg, RealignSwitch, realign_cfg_from_text, split_cfg_key_value},
    hook_util, menu_probe,
};
use RealignSwitch::{Attack, Guard, Movement, Sprint};
use anyhow::{Context, Result, ensure};
use std::{
    ffi::c_void,
    fs,
    io::Write,
    mem,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use windows::core::w;

const RESET: usize = 0x140cc7fc0;
const UPDATE: usize = 0x140cc7460;
const LABELS: usize = 0x140cc4f20;
const CHOICES: usize = 0x140cc5fc0;
const APPEND: usize = 0x140cada70;
const DROP_LABELS: usize = 0x140c609a0;
const DROP_CHOICE: usize = 0x140cbbcf0;
type Reset = unsafe extern "system" fn(usize) -> usize;
type Tick = unsafe extern "system" fn(usize, f32, u8) -> usize;
static ORIGINAL: OnceLock<Reset> = OnceLock::new();
static TICK: OnceLock<Tick> = OnceLock::new();
static CONFIG: OnceLock<PathBuf> = OnceLock::new();
// The game retains a byte pointer at widget+7d0. Only its menu thread
// touches that byte. Publish a separate snapshot for gameplay.
const ROWS: [RealignSwitch; 4] = [Guard, Movement, Sprint, Attack];
static MENU: [AtomicU8; ROWS.len()] = [const { AtomicU8::new(0) }; ROWS.len()];
const UNINITIALIZED: u8 = 0xff;
static LIVE: AtomicU8 = AtomicU8::new(UNINITIALIZED);

impl RealignSwitch {
    fn name(self) -> &'static str {
        match self {
            Guard => "防御回正朝向",
            Movement => "移动回正朝向",
            Sprint => "冲刺回正朝向",
            Attack => "攻击回正朝向",
        }
    }

    fn help(self) -> windows::core::PCWSTR {
        match self {
            Guard => w!("未锁定且无方向输入时，防御或弹反使角色面向镜头前方"),
            Movement => w!("未锁定时，普通移动和有方向的垫步以镜头前方为正面"),
            Sprint => w!("未锁定且无方向输入时，按住冲刺使角色面向镜头前方"),
            Attack => w!("未锁定时，攻击、使用流派技能或忍具可朝向镜头前方，手动方向输入优先"),
        }
    }

    fn enabled(self, mut cfg: RealignCfg) -> bool {
        *self.field(&mut cfg)
    }
}

fn snapshot(mut cfg: RealignCfg, mask: u8) -> RealignCfg {
    for (i, row) in ROWS.into_iter().enumerate() {
        *row.field(&mut cfg) = mask & (1 << i) != 0;
    }
    cfg
}

pub fn current(cfg: RealignCfg) -> Option<RealignCfg> {
    let mask = LIVE.load(Ordering::Acquire);
    (mask != UNINITIALIZED).then(|| snapshot(cfg, mask))
}

pub fn install(path: PathBuf, cfg: RealignCfg) -> Result<()> {
    for (addr, sig) in [
        (
            RESET,
            &[0x48, 0x8b, 0xc4, 0x55, 0x48, 0x8d, 0xa8, 0x18, 0xff, 0xff, 0xff][..],
        ),
        (UPDATE, &[0x48, 0x89, 0x5c, 0x24, 8, 0x44, 0x88, 0x44, 0x24, 0x18]),
        (UPDATE + 0x26, &[0x48, 0x8b, 0x97, 0xd0, 7, 0, 0]),
        (LABELS, &[0x48, 0x89, 0x4c, 0x24, 8, 0x53, 0x48, 0x83, 0xec, 0x30]),
        (CHOICES, &[0x48, 0x8b, 0xc4, 0x55, 0x48, 0x8d, 0x68, 0xe8]),
        (APPEND, &[0x4c, 0x8b, 0xdc, 0x53, 0x57, 0x48, 0x81, 0xec, 0xf8, 0, 0, 0]),
        (DROP_LABELS, &[0x48, 0x89, 0x4c, 0x24, 8, 0x57, 0x48, 0x83, 0xec, 0x30]),
        (DROP_CHOICE, &[0x48, 0x89, 0x4c, 0x24, 8, 0x57, 0x48, 0x83, 0xec, 0x30]),
        (0x140ccb386, &[0xe8, 0x35, 0xcc, 0xff, 0xff]),
    ] {
        ensure!(
            menu_probe::range_executable(addr, sig.len()) && menu_probe::has_expected_prefix(addr, sig),
            "unexpected option code at {addr:x}"
        );
    }
    CONFIG.set(path).ok().context("duplicate realign menu")?;
    let mut mask = 0;
    for (i, row) in ROWS.into_iter().enumerate() {
        let value = row.enabled(cfg) as u8;
        MENU[i].store(value, Ordering::Relaxed);
        mask |= value << i;
    }
    let tick = hook_util::create_hook_with_retry(
        UPDATE as *mut c_void,
        update as *mut c_void,
        "realign-menu update",
        false,
    )?;
    TICK.set(unsafe { mem::transmute::<*mut c_void, Tick>(tick) })
        .ok()
        .context("duplicate update")?;
    let original = hook_util::create_hook_with_retry(
        RESET as *mut c_void,
        reset_entry as *mut c_void,
        "realign-menu insert",
        false,
    )?;
    ORIGINAL
        .set(unsafe { mem::transmute::<*mut c_void, Reset>(original) })
        .ok()
        .context("duplicate insert")?;
    LIVE.store(mask, Ordering::Release);
    Ok(())
}

// Win64: forward the caller's return address without changing the stack.
// Reset is shared with other categories. Skip the initial setup wizard, which also appends a Next button.
#[unsafe(naked)]
unsafe extern "system" fn reset_entry(_: usize) -> usize {
    std::arch::naked_asm!("mov rdx, [rsp]","jmp {}",sym before_reset)
}
unsafe extern "system" fn before_reset(page: usize, caller: usize) -> usize {
    unsafe {
        if caller == 0x140ccb38b && menu_probe::range_readable(page + 0x1230, 16) {
            let rows = (page + 0x1230) as *const usize;
            if rows.read() != 0 && rows.add(1).read().checked_sub(rows.read()) == Some(4 * 0x100) {
                for (row, byte) in ROWS.into_iter().zip(&MENU) {
                    append(page, row, byte);
                }
            } else {
                log::warn!("realign-menu: unexpected camera row count, skipped");
            }
        }
        ORIGINAL.get().unwrap()(page)
    }
}

// The game copies its own string wrappers and choice vector during APPEND.
// Only replace the borrowed UTF-16 pointers. Their backing literals live forever.
unsafe fn append(page: usize, row: RealignSwitch, byte: &AtomicU8) {
    type Build = unsafe extern "system" fn(*mut usize) -> *mut usize;
    type DropTemp = unsafe extern "system" fn(*mut usize);
    type Add = unsafe extern "system" fn(usize, *mut usize, *mut u8, *mut usize, *const u8, u8) -> usize;
    let mut labels = [0usize; 0xb0 / 8];
    let mut choices = [0usize; 0x100 / 8];
    unsafe {
        mem::transmute::<usize, Build>(CHOICES)(choices.as_mut_ptr());
        mem::transmute::<usize, Build>(LABELS)(labels.as_mut_ptr());
        let count = choices[0xf8 / 8];
        if count == 2 && choices[0] as u8 == 1 && choices[0x78 / 8] as u8 == 0 {
            // Native strings borrow their UTF-16 storage after the constructor returns.
            labels[0x40 / 8] = match row {
                Guard => w!("防御回正朝向"),
                Movement => w!("移动回正朝向"),
                Sprint => w!("冲刺回正朝向"),
                Attack => w!("攻击回正朝向"),
            }
            .as_ptr() as usize;
            labels[0x78 / 8] = row.help().as_ptr() as usize;
            choices[1] = w!("开").as_ptr() as usize;
            choices[0x80 / 8] = w!("关").as_ptr() as usize;
            let default = 0u8;
            mem::transmute::<usize, Add>(APPEND)(
                page,
                labels.as_mut_ptr(),
                byte.as_ptr(),
                choices.as_mut_ptr(),
                &default,
                1,
            );
            log::info!("realign-menu: inserted {}", row.name());
        } else {
            log::error!("realign-menu: unexpected toggle choices");
        }
        mem::transmute::<usize, DropTemp>(DROP_LABELS)(labels.as_mut_ptr());
        for i in 0..count.min(2) {
            mem::transmute::<usize, DropTemp>(DROP_CHOICE)(choices.as_mut_ptr().add(i * 0x78 / 8));
        }
    }
}

unsafe extern "system" fn update(widget: usize, dt: f32, active: u8) -> usize {
    let ptr = unsafe { ((widget + 0x7d0) as *const *mut u8).read() };
    let result = unsafe { TICK.get().unwrap()(widget, dt, active) };
    if let Some(i) = MENU.iter().position(|byte| byte.as_ptr() == ptr) {
        let value = MENU[i].load(Ordering::Relaxed);
        let bit = 1u8 << i;
        if value <= 1 && (LIVE.load(Ordering::Acquire) & bit != 0) != (value != 0) {
            let row = ROWS[i];
            if value == 1 {
                LIVE.fetch_or(bit, Ordering::AcqRel);
            } else {
                LIVE.fetch_and(!bit, Ordering::AcqRel);
            }
            log::warn!("realign-menu: {}={value}", row.name());
            if let Err(err) = save(CONFIG.get().unwrap(), row, value != 0) {
                log::error!("realign-menu: save failed: {err:#}");
                use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MessageBoxW};
                unsafe {
                    let _ = MessageBoxW(
                        None,
                        w!("本次切换已生效，但未能保存到 battle_instinct.cfg。请检查文件和日志。"),
                        w!("回正朝向"),
                        MB_ICONWARNING,
                    );
                }
            }
        }
    }
    result
}

fn edited(text: &str, row: RealignSwitch, enabled: bool) -> String {
    let mut out = text.to_owned();
    let value = if enabled { "开" } else { "关" };
    // Match the parser's last-definition-wins rule, including legacy aliases.
    for line in text.split('\n').rev() {
        let Some((key, raw)) = split_cfg_key_value(line) else {
            continue;
        };
        if RealignSwitch::parse(&key.trim().to_ascii_lowercase()) != Some(row) {
            continue;
        }
        let token = raw.trim_start();
        let pos = token.as_ptr() as usize - text.as_ptr() as usize;
        let len = token
            .find(|c: char| c.is_whitespace() || matches!(c, '#' | ';'))
            .unwrap_or(token.len());
        out.replace_range(pos..pos + len, value);
        return out;
    }
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(nl);
    }
    out.push_str(&format!("{}: {value}{nl}", row.name()));
    out
}

fn save(path: &Path, row: RealignSwitch, enabled: bool) -> Result<()> {
    let old = fs::read_to_string(path)?;
    if row.enabled(realign_cfg_from_text(&old)) == enabled {
        return Ok(());
    }
    let new = edited(&old, row, enabled);
    let mut expected = realign_cfg_from_text(&old);
    *row.field(&mut expected) = enabled;
    ensure!(
        realign_cfg_from_text(&new) == expected,
        "realign config verification failed"
    );
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let pending = path.with_extension(format!("cfg.{stamp}.tmp"));
    let backup_temp = path.with_extension(format!("cfg.{stamp}.bak.tmp"));
    let mut file = fs::File::create_new(&pending)?;
    let result = (|| -> Result<()> {
        file.write_all(new.as_bytes())?;
        file.sync_all()?;
        drop(file);
        let backup = path.with_extension("cfg.realign.bak");
        ensure!(fs::read_to_string(path)? == old, "config changed externally");
        let mut copy = fs::File::create_new(&backup_temp)?;
        copy.write_all(old.as_bytes())?;
        copy.sync_all()?;
        drop(copy);
        fs::rename(&backup_temp, backup)?;
        ensure!(fs::read_to_string(path)? == old, "config changed during backup");
        fs::rename(&pending, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(pending);
        let _ = fs::remove_file(backup_temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_combinations_round_trip_without_changing_cooldown() {
        let mut cfg = RealignCfg {
            cooldown: 83,
            ..Default::default()
        };
        let mut text = String::from("回正冷却: 83帧\n");
        for mask in (0..16).chain((0..16).rev()) {
            let expected = snapshot(cfg, mask);
            for (i, row) in ROWS.into_iter().enumerate() {
                let on = mask & (1 << i) != 0;
                text = edited(&text, row, on);
                *row.field(&mut cfg) = on;
                assert_eq!(realign_cfg_from_text(&text), cfg);
            }
            assert_eq!(cfg, expected);
            assert_eq!(text.lines().count(), 5);
        }
    }

    #[test]
    fn old_config_names_round_trip_independently() {
        let text = "防御回正: 开\n移动回正: 开\n冲刺回正: 开\n攻击回正: 开\n回正冷却: 47\n";
        for (i, row) in ROWS.into_iter().enumerate() {
            let disabled = edited(text, row, false);
            let cfg = realign_cfg_from_text(&disabled);
            assert_eq!(
                cfg,
                snapshot(
                    RealignCfg {
                        cooldown: 47,
                        ..Default::default()
                    },
                    15 ^ (1 << i)
                )
            );
            assert_eq!(edited(&disabled, row, true), text);
        }
    }

    #[test]
    fn guard_menu_preserves_other_fields_and_aliases() {
        let input = "\u{feff}移动回正: 开\r\n防御回正: 关\r\n# PRE-TURN W：  off  # note\r\n攻击回正: 开\r\n";
        let output = edited(input, Guard, true);
        assert_eq!(output, input.replace("off", "开"));
        let mut cfg = realign_cfg_from_text(input);
        cfg.guard = true;
        assert_eq!(realign_cfg_from_text(&output), cfg);
        assert_eq!(edited(&output, Guard, false), input.replace("off", "关"));
        assert_eq!(edited("防御回正：", Guard, true), "防御回正：开");
        assert_eq!(
            edited("冲刺回正: 关\r\n# end", Guard, true),
            "冲刺回正: 关\r\n# end\r\n防御回正朝向: 开\r\n"
        );
    }
    #[test]
    fn guard_menu_switches_both_ways_and_backs_up() {
        let dir = std::env::temp_dir().join(format!(
            "bi-guard-{}",
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("test.cfg");
        let backup = path.with_extension("cfg.realign.bak");
        let original = "防御回正: 关\n回正冷却: 37\n";
        fs::write(&path, original).unwrap();
        save(&path, Guard, true).unwrap();
        save(&path, Guard, true).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), original);
        save(&path, Guard, false).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), original.replace("关", "开"));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        fs::remove_file(path).unwrap();
        fs::remove_file(backup).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
