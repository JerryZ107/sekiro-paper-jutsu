//! Opt-in startup experiment. No game assets are bundled with the DLL.
use crate::skill_gfx::transform;
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::Write,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
const FILE: &str = "menu/02_200_mainmenu.gfx";
const PICKER: &str = "menu/02_202_equipweaponselect.gfx";
static PICKER_ACTIVE: AtomicBool = AtomicBool::new(false);
pub fn picker_active() -> bool {
    PICKER_ACTIVE.load(Ordering::Acquire)
}
static ACTIVE: AtomicBool = AtomicBool::new(false);
pub fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

use crate::mod_path::directory;

#[cfg(test)]
fn install(game: &Path, on: bool) -> Result<()> {
    install_files(game, on, &[FILE]).map(|_| ())
}

fn install_files(game: &Path, on: bool, files: &[&'static str]) -> Result<usize> {
    let mods = directory(game, "")?;
    let stage = game.join("BI-menu-backup").join(format!(
        "{}-{}",
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
        std::process::id()
    ));
    let mut additions = String::new();
    let mut changed = Vec::new();
    for &file in files {
        let path = directory(game, file)?;
        ensure!(path == mods.join(file), "Mod 目录发生变化");
        let existed = path.try_exists()?;
        if !on && !existed {
            continue;
        }
        let source = if existed { path } else { game.join(file) };
        let input = fs::read(&source).with_context(|| format!("reading {}", source.display()))?;
        let patch = if file == PICKER {
            crate::skill_gfx::transform_picker
        } else {
            transform
        };
        let output = patch(&input, on)?;
        if existed && input == output {
            continue;
        }
        ensure!(patch(&output, on)? == output, "GFX verification failed");
        if changed.is_empty() {
            fs::create_dir_all(stage.parent().unwrap())?;
            fs::create_dir(&stage)?;
            fs::create_dir(stage.join("menu"))?;
            fs::create_dir_all(stage.join("pending/menu"))?;
            fs::write(stage.join("target.txt"), mods.to_string_lossy().as_bytes())?;
        }
        if existed {
            fs::write(stage.join(file), input)?;
        } else {
            additions.push_str(file);
            additions.push('\n');
        }
        let mut f = fs::File::create_new(stage.join("pending").join(file))?;
        f.write_all(&output)?;
        f.sync_all()?;
        changed.push(file);
    }
    if changed.is_empty() {
        return Ok(0);
    }
    fs::write(stage.join("new-files.txt"), additions)?;
    for &file in &changed {
        ensure!(directory(game, file)? == mods.join(file), "Mod 目录发生变化");
    }
    crate::step_startup::publish(&stage, &mods, changed)
}

pub fn activate_managed() {
    ACTIVE.store(true, Ordering::Release);
    PICKER_ACTIVE.store(true, Ordering::Release);
}

pub fn startup(game: &Path) {
    let on = game.join("skill_page.enable").is_file();
    if !on && !game.join("BI-menu-backup").is_dir() {
        return;
    }
    match install_files(game, on, &[FILE, PICKER]) {
        Ok(0) if on && !crate::inventory::native_blocked() => activate_managed(),
        Ok(n) if n > 0 && !crate::inventory::native_blocked() => crate::notice::restart_required(false),
        Ok(_) => (),
        Err(e) => {
            let msg = format!("技能第三页合并已停止，保留当前菜单。{e:#}");
            log::error!("skill-page: {msg}");
            crate::load_console::print_line(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unsafe_paths() {
        let tmp = std::env::temp_dir().join(format!("bi-menu-path-{}", std::process::id()));
        fs::create_dir(&tmp).unwrap();
        for value in [
            "..\\escape",
            "C:\\other",
            "\\\\network",
            "",
            "mods\nuseModOverrideDirectory=0",
            "mods\nmodOverrideDirectory=mods2",
        ] {
            fs::write(tmp.join("modengine.ini"), format!("modOverrideDirectory={value}")).unwrap();
            assert!(directory(&tmp, FILE).is_err());
        }
        fs::remove_dir_all(tmp).unwrap();
    }
    // Read inputs only. All publishing tests run in a private temporary tree.
    #[test]
    #[ignore = "set BI_MENU_INPUTS to semicolon-separated local GFX paths"]
    fn local_menus() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "bi-menu-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir(&root)?;
        fs::create_dir(root.join("menu"))?;
        for (index, input) in
            std::env::split_paths(&std::env::var_os("BI_MENU_INPUTS").context("BI_MENU_INPUTS")?).enumerate()
        {
            let base = fs::read(&input)?;
            println!("checking {}", input.display());
            if let Some(parent) = input.parent() {
                let path = parent.join("02_202_equipweaponselect.gfx");
                if path.is_file() {
                    println!("checking {}", path.display());
                    let original = fs::read(path)?;
                    let patched = crate::skill_gfx::transform_picker(&original, true)?;
                    assert!(patched.windows(16).any(|w| w == b"BI_SkillPage_v9_"));
                    assert!(crate::skill_gfx::transform_picker(&patched, true)? == patched);
                    let clean = crate::skill_gfx::transform_picker(&original, false)?;
                    assert!(crate::skill_gfx::transform_picker(&patched, false)? == clean);
                }
            }
            fs::write(root.join(FILE), &base)?;
            fs::write(
                root.join("modengine.ini"),
                format!("useModOverrideDirectory=1\nmodOverrideDirectory=\"\\custom{index}\""),
            )?;
            let dest = directory(&root, FILE)?;
            assert!(install_files(&root, true, &[FILE, PICKER]).is_err());
            assert!(!dest.exists(), "missing picker must not publish the main menu");
            install(&root, true)?;
            let merged = fs::read(&dest)?;
            let clean = transform(&base, false)?;
            assert!(merged.len() > clean.len());
            assert!(merged.windows(16).any(|w| w == b"BI_SkillPage_v7_"));
            let count = || fs::read_dir(root.join("BI-menu-backup")).unwrap().count();
            let before = count();
            install(&root, true)?;
            assert_eq!(count(), before);
            assert!(fs::read(&dest)? == merged);
            install(&root, false)?;
            assert!(fs::read(&dest)? == clean);
            install(&root, true)?;
            assert!(fs::read(&dest)? == merged);
            let mut changed = merged.clone();
            let marker = changed.windows(10).rposition(|w| w == b"ItemText_2").unwrap();
            changed[marker + 9] = b'3';
            fs::write(&dest, &changed)?;
            assert!(install(&root, true).is_err());
            assert!(install(&root, false).is_err());
            assert_eq!(fs::read(&dest)?, changed);
            assert_eq!(fs::read(root.join(FILE))?, base);
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
