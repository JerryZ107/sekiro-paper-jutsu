mod action;
mod binding_validation;
mod bindings;
mod boot;
mod cfg_meta;
mod config;
mod core;
mod device;
mod display_reset;
mod emblem_hud;
mod features;
mod frame;
mod game;
mod game_menu;
mod ground_merge;
mod hook_util;
mod input;
mod inventory;
mod load_console;
mod logger;
mod memory;
mod menu_probe;
mod mod_path;
mod notice;
mod realign_menu;
mod skill_gfx;
mod skill_layout;
mod skill_page;
mod step_effect;
mod step_startup;
mod ui;

use core::Mod;
use std::{
    cell::UnsafeCell,
    ffi::{OsStr, OsString, c_void},
    fs, mem,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread::{self},
    time::{Duration, Instant},
};

use frame::FRAMERATE;
use minhook::MinHook;
use windows::{
    Win32::{
        Foundation::{GetLastError, HINSTANCE, HMODULE},
        System::{
            LibraryLoader::{DisableThreadLibraryCalls, GetModuleFileNameW, GetProcAddress, LoadLibraryW},
            SystemInformation::GetSystemDirectoryW,
            SystemServices::DLL_PROCESS_ATTACH,
        },
    },
    core::{GUID, HRESULT, PCWSTR, s},
};

//----------------------------------------------------------------------------
//
//  Entry for the DLL
//
//----------------------------------------------------------------------------

#[unsafe(no_mangle)]
extern "system" fn DllMain(hmodule: HMODULE, call_reason: u32, _reserved: *mut c_void) -> bool {
    if call_reason == DLL_PROCESS_ATTACH {
        unsafe {
            let _ = DisableThreadLibraryCalls(hmodule);
        }

        let mut buf: Vec<u16> = vec![0; 260];
        let len = unsafe { GetModuleFileNameW(hmodule, buf.as_mut_slice()) } as usize;
        let dll_path = PathBuf::from(OsString::from_wide(&buf[..len]));
        let Some(dir_path) = dll_path.parent().map(|p| p.to_path_buf()) else {
            return true;
        };

        logger::init(&dir_path);
        log::warn!("dll: DllMain attach, logger ready");
        boot::on_dinput_attach(&dir_path);
        log::warn!("dll: DllMain attach done");

        // Never call LoadLibrary from DllMain: it can deadlock the Windows loader and
        // leave Steam stuck on "正在启动". Defer chainload + hook setup to a worker thread.
        thread::spawn(move || {
            let safe_mode = dir_path.join("safe_mode.enable").is_file();
            log::warn!("init: worker started (safe_mode={safe_mode})");
            if safe_mode {
                log::warn!("init: safe mode is on - skipping chainload, hooks, gamepad and UI");
                INIT_DONE.store(true, Ordering::Release);
                return;
            }
            // ModEngine must see the game's first file requests, including the title screen.
            // Even the uncached sidestep check can take several seconds.
            log::warn!("init: chainload begin");
            let started = Instant::now();
            let modengine_loaded = chainload(&dir_path);
            log::warn!("init: chainload done in {:?}", started.elapsed());
            if mod_path::managed(&dir_path) {
                match step_startup::managed(&dir_path) {
                    Ok(true) if modengine_loaded => skill_page::activate_managed(),
                    result => {
                        inventory::block_native_skills();
                        if let Err(e) = result {
                            log::error!("installer: {e:#}");
                            notice::merge_failed(&format!("{e:#}"));
                        }
                    }
                }
            } else if modengine_loaded {
                step_startup::after_chainload(&dir_path);
                skill_page::startup(&dir_path);
            }
            modify(&dir_path);
        });
    }
    true
}

//----------------------------------------------------------------------------
//
//  Redirect DirectInput8Create to the original dinput8.dll
//
//----------------------------------------------------------------------------

static DIRECT_INPUT8_CREATE: OnceLock<DirectInput8CreateFn> = OnceLock::new();

type DirectInput8CreateFn = fn(HINSTANCE, u32, *const GUID, *mut *mut c_void, HINSTANCE) -> HRESULT;

#[unsafe(no_mangle)]
extern "system" fn DirectInput8Create(
    hinst: HINSTANCE,
    dwversion: u32,
    riidltf: *const GUID,
    ppvout: *mut *mut c_void,
    punkouter: HINSTANCE,
) -> HRESULT {
    match load_dll() {
        Ok(proc) => proc(hinst, dwversion, riidltf, ppvout, punkouter),
        Err(e) => e.into(),
    }
}

fn load_dll() -> windows::core::Result<DirectInput8CreateFn> {
    if let Some(proc) = DIRECT_INPUT8_CREATE.get().copied() {
        return Ok(proc);
    }

    unsafe {
        let mut path = vec![0u16; 260];
        let len = GetSystemDirectoryW(Some(&mut path));
        path.truncate(len as usize);
        path.extend(OsStr::new("\\dinput8.dll").encode_wide());
        path.push(0);

        let hmodule = LoadLibraryW(PCWSTR::from_raw(path.as_ptr()))?;
        let Some(address) = GetProcAddress(hmodule, s!("DirectInput8Create")) else {
            return Err(GetLastError().into());
        };

        let proc: DirectInput8CreateFn = mem::transmute(address);
        let _ = DIRECT_INPUT8_CREATE.set(proc);
        log::debug!("Located DirectInput8Create at {address:p}.");
        Ok(proc)
    }
}

//----------------------------------------------------------------------------
//
//  Chainload other dinput8.dll files used by other MODs
//
//----------------------------------------------------------------------------

fn chainload(path: &Path) -> bool {
    let mut modengine_loaded = false;
    let res: anyhow::Result<()> = (|| {
        let mut names = Vec::new();
        for entry in fs::read_dir(path)?.filter_map(Result::ok) {
            let name = entry.file_name();
            let name_lossy = name.to_string_lossy().to_ascii_lowercase();
            if !name_lossy.starts_with("dinput8_") {
                continue;
            }
            if !name_lossy.ends_with(".dll") {
                continue;
            }
            names.push(name);
        }
        names.sort_by_key(|name| {
            let key = name.to_string_lossy().to_ascii_lowercase();
            (key != "dinput8_modengine.dll", key)
        });
        if names.is_empty() {
            load_console::print_line("  （未发现 dinput8_*.dll，跳过链式加载）");
        }
        for name in names {
            let lossy = name.to_string_lossy();
            let label = if lossy.to_ascii_lowercase().contains("modengine") {
                "正在启动 Mod Engine"
            } else {
                "正在加载"
            };
            load_console::print_line(&format!("  {label}: {lossy}"));
            let path = path.join(&name);
            let path = path.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
            let loaded = unsafe { LoadLibraryW(PCWSTR::from_raw(path.as_ptr())) };
            match loaded {
                Ok(_) => {
                    modengine_loaded |= lossy.eq_ignore_ascii_case("dinput8_modengine.dll");
                    log::debug!("Chainloaded dll: {name:?}");
                    load_console::print_line(&format!("  ✓ {lossy} 已加载"));
                }
                Err(e) => {
                    log::error!("Failed to chainload {name:?}: {e:?}");
                    load_console::print_line(&format!("  ✗ {lossy} 加载失败: {e}"));
                }
            }
        }
        Ok(())
    })();

    if let Err(e) = res {
        log::error!("Error occured when chainloading. {e:?}");
        load_console::print_line(&format!("链式加载出错: {e}"));
    }
    modengine_loaded
}

//----------------------------------------------------------------------------
//
//  Initialize the MOD
//
//----------------------------------------------------------------------------

/// Hook targets are already mapped into the game process when dinput8.dll loads.
/// Poll their committed pages/signature instead of always sleeping for 10 seconds.
const HOOK_READY_TIMEOUT: Duration = Duration::from_secs(10);
const HOOK_READY_POLL: Duration = Duration::from_millis(20);

fn hook_target_ready(address: usize, signature: &[u8]) -> bool {
    menu_probe::range_executable(address, signature.len()) && menu_probe::has_expected_prefix(address, signature)
}

fn wait_for_game_code() -> bool {
    let deadline = Instant::now() + HOOK_READY_TIMEOUT;
    loop {
        // MinHook needs committed executable pages for its input/damage targets.
        // The menu signature also rejects unsupported Sekiro executable builds.
        if game_menu::code_ready()
            && hook_target_ready(game::PROCESS_INPUT, &game::PROCESS_INPUT_PREFIX)
            && hook_target_ready(game::PLAYER_DAMAGE_REACTION, &game::PLAYER_DAMAGE_REACTION_PREFIX)
        {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(HOOK_READY_POLL);
    }
}

static PROCESS_INPUT_ORIG: OnceLock<fn(*mut game::InputHandler, usize) -> usize> = OnceLock::new();

/// Last completed startup step. Written only by the init worker; read by the
/// watchdog so a hang can be attributed to a specific phase.
static INIT_STEP: AtomicU8 = AtomicU8::new(0);
static INIT_DONE: AtomicBool = AtomicBool::new(false);

fn init_step_name(step: u8) -> &'static str {
    match step {
        0 => "not started",
        1 => "startup diagnostics",
        2 => "waiting for game code",
        3 => "game code checked",
        4 => "reading config / creating Mod (gamepad init)",
        5 => "Mod created",
        6 => "installing damage hook",
        7 => "installing process_input hook",
        8 => "installing menu hook",
        9 => "starting UI hooks",
        10 => "enabling MinHook hooks",
        11 => "init finished",
        _ => "unknown",
    }
}

fn init_step(step: u8, message: &str) {
    INIT_STEP.store(step, Ordering::Release);
    log::warn!("init[{step}]: {message} ({})", init_step_name(step));
}

/// Logs a loud error if startup is still stuck after 12 seconds. The worker
/// cannot be killed safely, but the step number tells us exactly where to look.
fn start_init_watchdog() {
    let _ = thread::Builder::new()
        .name("paper-jutsu-init-watchdog".into())
        .spawn(|| {
            for _ in 0..12 {
                thread::sleep(Duration::from_secs(1));
                if INIT_DONE.load(Ordering::Acquire) {
                    return;
                }
            }
            let step = INIT_STEP.load(Ordering::Acquire);
            log::error!(
                "init: still not finished after 12s at step {step} ({}) - inspect battle_instinct.log",
                init_step_name(step)
            );
        });
}

static STATE: OnceLock<State> = OnceLock::new();
static INPUT_STATE_BUSY: AtomicBool = AtomicBool::new(false);
static GAMEPLAY_LOGIC_ENABLED: AtomicBool = AtomicBool::new(true);

/// The process-input detour is only invoked by the game's main thread, and no
/// other thread ever touches the mod state. Avoid taking a mutex on every game
/// tick; the mutable reference is created only inside that detour.
struct State {
    modification: UnsafeCell<Mod>,
}

unsafe impl Sync for State {}

/// Re-entrancy guard for the lock-free `UnsafeCell` above. A second concurrent
/// or recursive call skips only the mod logic and still invokes the original
/// game function.
struct InputAccessGuard;

impl InputAccessGuard {
    fn acquire() -> Option<Self> {
        INPUT_STATE_BUSY
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self)
    }
}

impl Drop for InputAccessGuard {
    fn drop(&mut self) {
        INPUT_STATE_BUSY.store(false, Ordering::Release);
    }
}

fn modify(path: &Path) {
    start_init_watchdog();
    let safe_mode = path.join("safe_mode.enable").is_file();
    if safe_mode {
        log::warn!("init: safe mode is on - skipping hooks, gamepad and UI");
        INIT_DONE.store(true, Ordering::Release);
        return;
    }

    init_step(1, "initializing startup diagnostics");
    let gameplay_disabled = path.join("disable_gameplay_logic.enable").is_file();
    GAMEPLAY_LOGIC_ENABLED.store(!gameplay_disabled, Ordering::Release);
    if gameplay_disabled {
        log::warn!("diagnostic: gameplay MOD logic disabled by marker file");
    }
    let damage_hook_disabled = path.join("disable_damage_hook.enable").is_file();
    let path = path.join("battle_instinct.cfg");
    load_console::print_line("等待游戏代码就绪…");
    init_step(2, "waiting for game code");
    let ready_started = Instant::now();
    let code_ready = wait_for_game_code();
    init_step(
        3,
        if code_ready {
            "game code ready"
        } else {
            "game code timeout"
        },
    );
    if code_ready {
        load_console::print_line(&format!(
            "  游戏代码已就绪（{:.3} 秒）",
            ready_started.elapsed().as_secs_f32()
        ));
    } else {
        load_console::print_line("  ✗ 游戏代码就绪超时，继续尝试安装钩子");
        log::error!(
            "hook targets were not readable after {} s",
            HOOK_READY_TIMEOUT.as_secs()
        );
    }

    load_console::print_line("读取配置 battle_instinct.cfg …");
    let result = (|| unsafe {
        let ui_cfg_path = path.clone();
        menu_probe::start_menu_monitor();
        init_step(4, "reading config and creating Mod (this includes gamepad init)");
        let modification = Mod::new(&path)?;
        let realign = modification.realign_config();
        init_step(5, "Mod created");
        log::warn!(
            "perf: event-driven inventory refresh, WASD polling, physical W hook for pre-turn, dynamic mouse hook"
        );

        load_console::print_line("安装伤害事件钩子…");
        init_step(6, "installing damage hook");
        if damage_hook_disabled {
            log::warn!("diagnostic: player damage reaction hook disabled by marker file");
            load_console::print_line("  伤害事件钩子已跳过（诊断模式）");
        } else if let Err(e) = features::flow::install_damage_hook() {
            log::error!("Failed to install damage reaction hook: {e:?}");
            load_console::print_line(&format!("  伤害事件钩子安装失败: {e}"));
        } else {
            load_console::print_line("  伤害事件钩子已安装");
        }

        load_console::print_line("安装输入钩子…");
        init_step(7, "installing process_input hook");
        let target = game::PROCESS_INPUT as *mut c_void;
        let detour = process_input as *mut c_void;
        let mut process_input_hook_ready = false;
        match hook_util::create_hook_with_retry(target, detour, "process_input", true) {
            Ok(process_input_orig) => {
                let process_input_orig = mem::transmute(process_input_orig);
                match PROCESS_INPUT_ORIG.set(process_input_orig) {
                    Ok(()) => {
                        process_input_hook_ready = true;
                        load_console::print_line("  ✓ 输入 Hook 已安装");
                    }
                    Err(_) => {
                        log::error!("Failed to set PROCESS_INPUT_ORIG");
                        load_console::print_line("  ✗ 输入 Hook 原始函数保存失败");
                    }
                }
            }
            Err(error) => {
                log::error!("Failed to install process_input hook: {error:?}");
                load_console::print_line(&format!("  ✗ 输入 Hook 安装失败（UI 继续尝试启动）: {error:?}"));
            }
        }

        let state = State {
            modification: UnsafeCell::new(modification),
        };

        // Facing realign (docs/朝向回正调研.md). The camera hook is the only way
        // to reach the camera object, so it is always installed; it just fails
        // softly (and the pre-turn falls back to the synthetic W) on unknown
        // builds. `facing_probe.enable` additionally turns on the FACING log.
        let marker = |name: &str| {
            path.parent()
                .map(|dir| dir.join(name).is_file())
                .unwrap_or(false)
        };
        let facing_logging = marker("facing_probe.enable");
        let facing_hold = marker("facing_hold.enable");
        let facing_dump = marker("facing_dump.enable");
        load_console::print_line("安装朝向钩子…");
        match features::facing_probe::install(facing_logging, facing_hold) {
            Ok(()) => load_console::print_line(&format!(
                "  ✔ 朝向钩子已安装（日志={facing_logging}, 持续写入={facing_hold}, 结构转储={facing_dump}）"
            )),
            Err(error) => {
                log::error!("facing hook install failed: {error:#}");
                load_console::print_line(&format!("  ✗ 朝向钩子安装失败，回正退回 3 帧 W: {error:#}"));
            }
        }
        let menu_enabled = !marker("disable_guard_menu.enable") && !marker("disable_realign_menu.enable");
        // Install once, even with an all-off cfg. Input arms these hooks only when requested.
        if (menu_enabled || realign.action) && !marker("facing_off.enable") {
            match features::facing_probe::attack_turn::install() {
                Ok(()) => load_console::print_line("  ✔ 普攻转向只读记录已安装"),
                Err(e) => {
                    log::error!("ATTACK_TURN disabled: {e:#}");
                    load_console::print_line(&format!("  ✗ 普攻转向记录不可用 {e:#}"));
                }
            }
        }
        if (menu_enabled || realign.moving || realign.action) && !marker("facing_off.enable") {
            match features::facing_probe::movement::install() {
                Ok(()) => load_console::print_line("  ✔ V6 移动与普攻瞄准钩子已安装"),
                Err(e) => {
                    log::error!("movement realign disabled: {e:#}");
                    load_console::print_line(&format!("  ✗ V6 移动与普攻瞄准不可用 {e:#}"));
                }
            }
        }
        if facing_dump {
            features::facing_probe::request_dump();
        }
        features::facing_probe::enable_anim_log(marker("facing_anim.enable"));
        // Diagnostics: leave the facing alone entirely so vanilla behaviour can
        // be observed (the realign otherwise masks it every single frame).
        features::facing_probe::disable_realign(marker("facing_off.enable"));

        if !marker("facing_off.enable") && menu_enabled {
            if let Err(error) = realign_menu::install(path.clone(), realign) {
                log::error!("realign-menu: {error:#}");
                load_console::print_line(&format!("回正朝向菜单不可用，沿用配置文件 {error:#}"));
            }
        }

        if STATE.set(state).is_err() {
            log::error!("Failed to set STATE");
            load_console::print_line("  ✗ 战斗状态初始化失败（UI 继续尝试启动）");
        }

        load_console::print_line("安装菜单选中项 Hook…");
        init_step(8, "installing menu hook");
        if let Err(error) = game_menu::install_hooks() {
            log::error!("menu hook install failed: {error:#}");
            load_console::print_line(&format!("  ✗ 菜单选中项 Hook 安装失败（战斗功能继续）: {error:#}"));
        } else {
            load_console::print_line("  ✔ 菜单选中项 Hook 已安装");
        }

        if let Err(error) = emblem_hud::install() {
            log::warn!("emblem HUD: keeping vanilla behavior: {error:#}");
        }

        let overlay_disabled = path
            .parent()
            .map(|dir| dir.join("disable_overlay.enable").is_file())
            .unwrap_or(false);
        if overlay_disabled {
            init_step(9, "UI/overlay disabled by disable_overlay.enable");
            load_console::print_line("  UI/Overlay disabled (ablation test: combat hooks only)");
            log::warn!(
                "ui: disabled by disable_overlay.enable; Present/ResizeBuffers/Present1/RawInput/cursor/WndProc hooks and CPU painter will not be installed"
            );
        } else {
            init_step(9, "starting UI hooks");
            if let Err(error) = ui::start(ui_cfg_path) {
                log::error!("ui/input hook startup failed: {error:#}");
                load_console::print_line(&format!(
                    "  UI hook startup failed (combat features continue): {error:#}"
                ));
            }
        }
        if !overlay_disabled && let Some(dir) = path.parent() {
            display_reset::arm(dir);
        }
        init_step(10, "enabling MinHook hooks");
        if let Err(error) = MinHook::enable_all_hooks() {
            log::error!("Failed to enable MinHook hooks: {error:?}");
            load_console::print_line(&format!("  ✗ 启用 Hook 失败: {error:?}"));
        } else {
            log::warn!("Paper Jutsu hook enabled (process_input={process_input_hook_ready}).");
        }

        Ok::<_, anyhow::Error>(())
    })();

    init_step(11, "init finished");
    INIT_DONE.store(true, Ordering::Release);
    match result {
        Ok(()) => load_console::finish(true, None),
        Err(e) => {
            log::error!("Errored occured when modifying the game. {e:?}");
            load_console::finish(false, Some(&format!("{e:#}")));
        }
    }
}

fn process_input(input_handler: *mut game::InputHandler, arg: usize) -> usize {
    let input_handler = unsafe {
        FRAMERATE.tick();
        input_handler.as_mut().expect("input_handler is null")
    };

    features::facing_probe::movement::disarm();
    display_reset::tick();
    features::facing_probe::attack_turn::disarm();
    // Drop the prior frame's hold before tick can snap a normal attack's starting yaw.
    if input_handler.action & action::ATTACK != 0 && core::plain_attack_input(input_handler.action) {
        features::facing_probe::cancel_hold();
    }
    if GAMEPLAY_LOGIC_ENABLED.load(Ordering::Acquire) && !crate::ui::overlay_open() {
        if let Some(state) = STATE.get() {
            // Safety: the guard prevents concurrent/re-entrant access. The UI and
            // background threads never read or mutate `Mod`.
            if let Some(_guard) = InputAccessGuard::acquire() {
                let modification = unsafe { &mut *state.modification.get() };
                modification.sync_realign();
                features::facing_probe::tick();
                modification.process_input(input_handler);
            }
        }
    } else if let Some(state) = STATE.get() {
        // Never leave the experimental synthetic W held while menus/overlays
        // stop gameplay ticks.
        if let Some(_guard) = InputAccessGuard::acquire() {
            let modification = unsafe { &mut *state.modification.get() };
            modification.cancel_pretend_w();
        }
    }

    let result = if let Some(process_input_orig) = PROCESS_INPUT_ORIG.get() {
        process_input_orig(input_handler, arg)
    } else {
        // Hook not fully ready: fall back to the raw game function.
        let process_input_orig: fn(*mut game::InputHandler, usize) -> usize =
            unsafe { mem::transmute(game::PROCESS_INPUT) };
        process_input_orig(input_handler, arg)
    };

    // The synthetic W must stay held through the original call on its last
    // frame, then be released before the next input sample.
    if let Some(state) = STATE.get() {
        if let Some(_guard) = InputAccessGuard::acquire() {
            let modification = unsafe { &mut *state.modification.get() };
            modification.after_process_input();
        }
    }

    result
}
