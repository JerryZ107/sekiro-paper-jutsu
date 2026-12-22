//! Opt-in startup experiment. No game assets are bundled with the DLL.
use crate::skill_gfx::transform;
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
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

fn directory(game: &Path, file: &str) -> Result<PathBuf> {
    let ini = fs::read_to_string(game.join("modengine.ini"))?;
    let mut found = None;
    for line in ini.trim_start_matches('\u{feff}').lines() {
        let Some((key, value)) = line.split(';').next().unwrap_or_default().split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        match key.trim().to_ascii_lowercase().as_str() {
            "loaduxmfiles" => ensure!(value == "0", "UXM overrides enabled"),
            "usemodoverridedirectory" => ensure!(value == "1", "ModEngine override disabled"),
            "modoverridedirectory" => ensure!(found.replace(value).is_none(), "duplicate override directory"),
            _ => (),
        }
    }
    let value = found.context("missing modOverrideDirectory")?;
    let rel = value.strip_prefix(['\\', '/']).unwrap_or(value);
    ensure!(
        !rel.is_empty()
            && !rel.contains([':', '"'])
            && Path::new(rel).components().all(|c| matches!(c, Component::Normal(_))),
        "unsafe mod directory"
    );
    let mut path = game.to_owned();
    for component in Path::new(rel).components().chain(Path::new(file).components()) {
        path.push(component);
        if path.try_exists()? {
            ensure!(
                !fs::symlink_metadata(&path)?.is_symlink() && path.canonicalize()?.starts_with(game.canonicalize()?),
                "redirected mod path"
            );
        }
    }
    Ok(path)
}

fn install(game: &Path, on: bool) -> Result<()> {
    install_file(game, on, FILE)
}
fn install_file(game: &Path, on: bool, file: &str) -> Result<()> {
    let transform = if file == PICKER {
        crate::skill_gfx::transform_picker
    } else {
        transform
    };
    let path = directory(game, file)?;
    let existed = path.try_exists()?;
    if !on && !existed {
        return Ok(());
    }
    let source = if existed { path.clone() } else { game.join(file) };
    let input = fs::read(&source).with_context(|| format!("reading {}", source.display()))?;
    let output = transform(&input, on)?;
    if output == input && existed {
        return Ok(());
    }
    ensure!(transform(&output, on)? == output, "GFX verification failed");
    let stage = game.join("BI-menu-backup").join(format!(
        "{}-{}",
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
        std::process::id()
    ));
    fs::create_dir_all(stage.parent().unwrap())?;
    fs::create_dir(&stage)?;
    fs::write(stage.join("target.txt"), path.to_string_lossy().as_bytes())?;
    if existed {
        fs::write(stage.join(path.file_name().unwrap()), &input)?;
    }
    let pending = stage.join("pending.gfx");
    let mut f = fs::File::create_new(&pending)?;
    f.write_all(&output)?;
    f.sync_all()?;
    drop(f);
    fs::create_dir_all(path.parent().unwrap())?;
    ensure!(
        directory(game, file)? == path && fs::read(&source)? == input,
        "menu changed during preparation"
    );
    if existed {
        fs::rename(&pending, &path)?
    } else {
        crate::step_startup::move_new(&pending, &path)?
    }
    log::info!(
        "skill-page: {} -> {} bytes, backup {}",
        input.len(),
        output.len(),
        stage.display()
    );
    Ok(())
}
pub fn startup(game: &Path) {
    let on = game.join("skill_page.enable").is_file();
    if !on && !game.join("BI-menu-backup").is_dir() {
        return;
    }
    match install(game, on) {
        Ok(()) => {
            match install_file(game, on, PICKER) {
                Ok(()) => PICKER_ACTIVE.store(on, Ordering::Release),
                Err(e) => {
                    let msg = format!("选择装备菜单合并已停止，保留原文件。{e:#}");
                    log::error!("{msg}");
                    crate::load_console::print_line(&msg);
                }
            }
            ACTIVE.store(on, Ordering::Release);
            log::info!("skill-page: enabled={on}");
        }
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
