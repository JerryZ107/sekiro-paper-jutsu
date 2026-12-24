//! Prepare sidesteps in the background after ModEngine loads.
//! Only this worker publishes edits. The helper never writes live resources.
use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail, ensure};
use windows::{Win32::Storage::FileSystem::MoveFileW, core::PCWSTR};

const FILES: [&str; 4] = [
    "chr/c0000_a000_hi.anibnd.dcx",
    "chr/c0000.anibnd.dcx",
    "chr/c0000.behbnd.dcx",
    "action/script/c0000_transition.hks",
];
const NATIVE_FILES: [&str; 7] = [
    "param/gameparam/gameparam.parambnd.dcx",
    "event/common.emevd.dcx",
    "msg/zhocn/item.msgbnd.dcx",
    "msg/zhotw/item.msgbnd.dcx",
    "msg/engus/item.msgbnd.dcx",
    "msg/jpnjp/item.msgbnd.dcx",
    "msg/thath/item.msgbnd.dcx",
];
pub(crate) const NATIVE_CONFIG: &str = "BI-native/pwsh.txt";
const PAPER: &str = include_str!("../tools/patch_paper_params.ps1");
const MERGER: &str = include_str!("../tools/ashina_step/build_native_skills.ps1");
const STAMP: &str = "battle_instinct_step.stamp";
use crate::ground_merge::{GROUND_STEP, merge_ground_step};

pub(super) fn managed(game: &Path) -> Result<bool> {
    let status = Command::new(game.join("BI-Setup.exe"))
        .current_dir(game)
        .creation_flags(0x0800_0000)
        .arg("startup")
        .arg(game)
        .status()?;
    match status.code() {
        Some(0) => Ok(true),
        Some(12) => {
            crate::step_effect::verify_after_late_write();
            Ok(true)
        }
        Some(10 | 11) => {
            crate::notice::restart_required(status.code() == Some(11));
            Ok(false)
        }
        _ => bail!("自动合并失败，请检查 BI-setup.log"),
    }
}

fn camera_steps(game: &Path) -> Result<bool> {
    let cfg = game.join("battle_instinct.cfg");
    if !cfg.try_exists()? || game.join("facing_off.enable").try_exists()? {
        return Ok(false);
    }
    // With no direction hint the merged HKS executes the original unlocked step.
    // Prepare it even when starting with movement off so toggles need no file writes.
    if !game.join("disable_guard_menu.enable").try_exists()?
        && !game.join("disable_realign_menu.enable").try_exists()?
    {
        return Ok(true);
    }
    Ok(crate::core::realign_cfg_from_text(&fs::read_to_string(cfg)?).moving)
}

fn stage_ground_step(stage: &Path, mods: &Path, enabled: bool) -> Result<()> {
    let name = FILES[3];
    let pending = stage.join("pending").join(name);
    let prepared = pending.try_exists()?;
    let source = fs::read_to_string(if prepared { pending.clone() } else { mods.join(name) })?;
    if let Some(merged) = merge_ground_step(&source, enabled)? {
        if !prepared {
            let backup = stage.join(name);
            fs::create_dir_all(backup.parent().unwrap())?;
            fs::write(backup, source)?;
            fs::create_dir_all(pending.parent().unwrap())?;
        }
        fs::write(pending, merged)?;
    }
    Ok(())
}

fn target(game: &Path, s: &str) -> Result<PathBuf> {
    let path = PathBuf::from(s);
    let rel = path.strip_prefix(game)?;
    ensure!(
        !rel.as_os_str().is_empty() && rel.components().all(|c| matches!(c, Component::Normal(_))),
        "invalid mod directory"
    );
    Ok(path)
}

// Content changes invalidate the cache even if an archive preserved its timestamps.
fn fingerprint(game: &Path, mods: &Path) -> Result<String> {
    let mut h = DefaultHasher::new();
    GROUND_STEP.hash(&mut h);
    camera_steps(game)?.hash(&mut h);
    let exe = fs::metadata(game.join("AshinaStep.exe"))?;
    (exe.len(), exe.modified()?).hash(&mut h);
    let ini = game.join("modengine.ini");
    if ini.try_exists()? {
        fs::read(ini)?.hash(&mut h);
    }
    for name in FILES {
        fs::read(mods.join(name))?.hash(&mut h);
    }
    if game.join(NATIVE_CONFIG).try_exists()? {
        MERGER.hash(&mut h);
        PAPER.hash(&mut h);
        fs::read(game.join("battle_instinct.cfg")).ok().hash(&mut h);
        for name in NATIVE_FILES {
            let file = mods.join(name);
            name.hash(&mut h);
            if file.try_exists()? {
                fs::read(file)?.hash(&mut h);
            } else if name.starts_with("msg/") && !game.join(name).try_exists()? {
                "unavailable language".hash(&mut h);
            } else {
                bail!("missing native resource {name}");
            }
        }
    }
    Ok(format!("{:016x}\n{}", h.finish(), mods.display()))
}

fn cached(game: &Path) -> Result<bool> {
    let stamp = fs::read_to_string(game.join(STAMP))?;
    let (_, path) = stamp.split_once('\n').context("missing mod directory")?;
    let mods = target(game, path)?;
    Ok(mods == crate::mod_path::directory(game, "")? && fingerprint(game, &mods)? == stamp)
}

fn prepare(game: &Path, stage: &Path) -> Result<()> {
    let report = fs::File::create(game.join("battle_instinct_step.log"))?;
    let mut child = Command::new(game.join("AshinaStep.exe"))
        .current_dir(game)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .stdin(Stdio::null())
        .stdout(report.try_clone()?)
        .stderr(report)
        .arg("--prepare")
        .arg(game)
        .arg(stage)
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "step preparation failed: {status}");
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("step preparation timed out");
        }
        thread::sleep(Duration::from_millis(15));
    }
}

// MoveFileW fails if a new mod appeared at the destination since preflight.
pub(crate) fn move_new(src: &Path, dest: &Path) -> std::io::Result<()> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
    let (from, to) = (wide(src), wide(dest));
    // SAFETY: both paths are NUL-terminated and live for the call.
    unsafe { MoveFileW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr())) }.map_err(std::io::Error::other)
}

// Run only against a staging directory. publish() validates the snapshots
// against live files and commits actions, events, params and text together.
fn prepare_skills(game: &Path, mods: &Path, stage: &Path) -> Result<()> {
    let helper = game.join("BI-native");
    let shell = fs::read_to_string(game.join(NATIVE_CONFIG))?;
    let script = stage.join("skills.ps1");
    fs::write(&script, MERGER)?;
    let paper = stage.join("paper.ps1");
    fs::write(&paper, PAPER)?;
    let report = fs::OpenOptions::new()
        .append(true)
        .open(game.join("battle_instinct_step.log"))?;
    let status = Command::new(shell.trim())
        .current_dir(game)
        .creation_flags(0x0800_0000)
        .stdin(Stdio::null())
        .stdout(report.try_clone()?)
        .stderr(report)
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(&script)
        .arg("-Game")
        .arg(game)
        .arg("-Mods")
        .arg(mods)
        .arg("-Stage")
        .arg(stage)
        .arg("-OutputDir")
        .arg(stage.join("native"))
        .arg("-LibraryDir")
        .arg(&helper)
        .arg("-Defs")
        .arg(&helper)
        .status()?;
    ensure!(status.success(), "native skills conflict; see battle_instinct_step.log");
    fs::remove_file(script)?;
    fs::remove_file(paper)?;
    Ok(())
}

pub(crate) fn publish(stage: &Path, mods: &Path, names: impl IntoIterator<Item = &'static str>) -> Result<usize> {
    let pending = stage.join("pending");
    let new = fs::read_to_string(stage.join("new-files.txt"))?;
    let mut edits = Vec::new();
    for name in names {
        let dest = mods.join(name);
        let native = NATIVE_FILES.contains(&name);
        let src = if native {
            stage.join("native").join(name)
        } else {
            pending.join(name)
        };
        if !src.try_exists()? {
            ensure!(native || dest.is_file(), "missing resource: {name}");
            continue;
        }
        let original = stage.join(name);
        let added = new.lines().any(|line| line == name);
        if added {
            ensure!(!dest.try_exists()?, "new mod installed during startup: {name}");
        } else {
            ensure!(
                fs::read(&dest)? == fs::read(&original)?,
                "mod changed during startup: {name}"
            );
        }
        fs::create_dir_all(dest.parent().unwrap())?;
        edits.push((src, dest, original, added));
    }
    for (index, (src, dest, _, added)) in edits.iter().enumerate() {
        let result = if *added {
            move_new(src, dest)
        } else {
            fs::rename(src, dest)
        };
        if let Err(error) = result {
            for (_, path, original, added) in edits[..index].iter().rev() {
                let restored = if *added {
                    fs::remove_file(path)
                } else {
                    fs::copy(original, path).map(|_| ())
                };
                if let Err(e) = restored {
                    log::error!("resource rollback failed for {}: {e}", path.display());
                }
            }
            return Err(error).with_context(|| format!("publishing {}", dest.display()));
        }
    }
    Ok(edits.len())
}

#[cfg(test)]
fn install(game: &Path) -> Result<usize> {
    Ok(install_resources(game)?.0)
}

fn install_resources(game: &Path) -> Result<(usize, bool)> {
    if cached(game).unwrap_or(false) {
        return Ok((0, false));
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let backups = game.join("BI-step-backup");
    fs::create_dir_all(&backups)?;
    let stage = backups.join(format!("auto-{now}-{}", std::process::id()));
    fs::create_dir(&stage)?;
    if let Err(e) = prepare(game, &stage) {
        let _ = fs::remove_dir(&stage);
        return Err(e);
    }
    let mods = target(game, &fs::read_to_string(stage.join("target.txt"))?)?;
    let cfg = game.join("battle_instinct.cfg");
    let before = fs::read(&cfg).ok();
    let enabled = camera_steps(game)?;
    stage_ground_step(&stage, &mods, enabled)?;
    if game.join(NATIVE_CONFIG).try_exists()? {
        prepare_skills(game, &mods, &stage)?;
    }
    ensure!(
        before == fs::read(&cfg).ok() && camera_steps(game)? == enabled,
        "移动回正设置在合并期间已改变"
    );
    for name in FILES.into_iter().chain(NATIVE_FILES) {
        ensure!(
            crate::mod_path::directory(game, name)? == mods.join(name),
            "Mod 目录发生变化"
        );
    }
    let native_changed = stage.join("native").is_dir();
    let count = publish(&stage, &mods, FILES.into_iter().chain(NATIVE_FILES))?;
    if count == 0 {
        for name in ["target.txt", "new-files.txt"] {
            let _ = fs::remove_file(stage.join(name));
        }
        let _ = fs::remove_dir(&stage);
    } else {
        log::warn!("sidestep: installed {count} files, backup {}", stage.display());
    }
    fs::write(game.join(STAMP), fingerprint(game, &mods)?)?;
    Ok((count, native_changed))
}

pub(super) fn after_chainload(game: &Path) {
    if !game.join("AshinaStep.exe").is_file() {
        return;
    }
    // Native IDs must settle before the first inventory or menu lookup.
    if game.join(NATIVE_CONFIG).is_file() {
        run(game);
        return;
    }
    let game = game.to_owned();
    if let Err(e) = thread::Builder::new()
        .name("sidestep-startup".into())
        .spawn(move || run(&game))
    {
        log::error!("sidestep: failed to start worker: {e}");
    }
}

fn run(game: &Path) {
    let start = Instant::now();
    match install_resources(game) {
        Ok((_, true)) => {
            crate::inventory::block_native_skills();
            crate::notice::restart_required(false);
        }
        Ok((n, false)) => {
            log::warn!("sidestep: ready, {n} changes in {:?}", start.elapsed());
            if n > 0 {
                crate::step_effect::verify_after_late_write();
            }
        }
        Err(e) => {
            if game.join(NATIVE_CONFIG).is_file() {
                crate::inventory::block_native_skills();
            }
            log::error!("sidestep: {e:#}");
            crate::load_console::print_line("侧身未自动追加，请检查 battle_instinct_step.log");
            crate::notice::sidestep_append_failed(&format!("{e:#}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_menu_prepares_steps_even_when_starting_off() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "bi-cam-{}",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir(&dir)?;
        let cfg = dir.join("battle_instinct.cfg");
        assert!(!camera_steps(&dir)?);
        fs::write(&cfg, include_str!("../res/battle_instinct_zh.cfg"))?;
        assert!(camera_steps(&dir)?);
        fs::write(&cfg, "移动回正朝向: 开")?;
        assert!(camera_steps(&dir)?);
        let off = dir.join("facing_off.enable");
        fs::write(&off, "")?;
        assert!(!camera_steps(&dir)?);
        fs::remove_file(off)?;
        fs::remove_file(cfg)?;
        fs::remove_dir(dir)?;
        Ok(())
    }

    #[test]
    fn camera_step_preserves_other_mods_and_round_trips() -> Result<()> {
        let base = include_str!("../third_party/ashina_step/action/script/c0000_transition.hks");
        for nl in ["\n", "\r\n"] {
            let custom = base
                .replace("\r\n", "\n")
                .replace('\n', nl)
                .replace("FireEvent(\"W_GroundStep\")", "CustomStepEvent()");
            let merged = merge_ground_step(&custom, true)?.unwrap();
            assert!(merged.contains("CustomStepEvent()"));
            assert!(merge_ground_step(&merged, true)?.is_none());
            assert_eq!(merge_ground_step(&merged, false)?.unwrap(), custom);
            assert!(merge_ground_step(&custom.replace("stickAngle = 0", "stickAngle = 40"), true).is_err());
            assert!(merge_ground_step(&merged.replace("stickAngle = -90", "stickAngle = -60"), false).is_err());
            let legacy = merged.replace(
                &GROUND_STEP.trim_end().replace("\r\n", "\n").replace('\n', nl),
                &include_str!("ground_step_v5.hks")
                    .trim_end()
                    .replace("\r\n", "\n")
                    .replace('\n', nl),
            );
            assert_eq!(merge_ground_step(&legacy, true)?.unwrap(), merged);
            assert_eq!(merge_ground_step(&legacy, false)?.unwrap(), custom);
        }
        Ok(())
    }

    #[test]
    fn rejects_paths_outside_mod_root() {
        let root = Path::new(r"D:\Game");
        assert!(target(root, r"D:\Game\mods").is_ok());
        for bad in [r"D:\Game", r"D:\Game\..\mods", r"D:\Game2\mods", r"C:\mods"] {
            assert!(target(root, bad).is_err());
        }
    }

    #[test]
    #[ignore = "requires a disposable pre-passive native patch with all five languages available"]
    fn native_upgrade_and_repair() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("BI_STEP_FIXTURE").context("BI_STEP_FIXTURE")?);
        ensure!(root.join("sekiro.exe").metadata()?.len() == 0 && root.join("test-only").exists());
        let common = root.join("mods/event/common.emevd.dcx");
        let old = fs::read(&common)?;
        assert_eq!(install(&root)?, NATIVE_FILES.len());
        let patched = fs::read(&common)?;
        assert_ne!(old, patched);
        assert_eq!(install(&root)?, 0);
        fs::remove_file(root.join(STAMP))?;
        assert_eq!(install(&root)?, 0);
        fs::write(&common, old)?;
        assert_eq!(install(&root)?, 1);
        assert_eq!(fs::read(common)?, patched);
        Ok(())
    }

    #[test]
    #[ignore = "requires a disposable BI_STEP_FIXTURE with the release helper and game resources"]
    fn packaged_startup() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("BI_STEP_FIXTURE").context("BI_STEP_FIXTURE")?);
        ensure!(root.join("sekiro.exe").metadata()?.len() == 0 && root.join("test-only").exists());
        let mods = root.join("mods");
        let start = Instant::now();
        assert_eq!(install(&root)?, 4);
        println!("Clean: {:?}", start.elapsed());
        for name in FILES {
            assert_eq!(
                fs::read(mods.join(name))?,
                fs::read(Path::new("third_party/ashina_step").join(name))?
            );
        }
        let stamp = root.join(STAMP);
        let first = fs::metadata(&stamp)?.modified()?;
        let start = Instant::now();
        assert_eq!(install(&root)?, 0);
        println!("Cached: {:?}", start.elapsed());
        assert_eq!(fs::metadata(&stamp)?.modified()?, first);
        fs::write(root.join("modengine.ini"), "modOverrideDirectory=\"\\custom\"\r\n")?;
        let custom = root.join("custom");
        let script = custom.join(FILES[3]);
        let prior = fs::read(&script)?;
        // Simulate an editor holding the second file open during publication.
        use std::os::windows::fs::OpenOptionsExt;
        let first_clip = fs::read(custom.join(FILES[0]))?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(custom.join(FILES[1]))?;
        let err = install(&root).unwrap_err();
        assert!(err.to_string().contains("publishing"), "{err:#}");
        drop(lock);
        assert!(fs::read(custom.join(FILES[0]))? == first_clip);
        assert!(!custom.join(FILES[2]).exists());
        assert!(fs::read(&script)? == prior);
        let start = Instant::now();
        assert_eq!(install(&root)?, 4);
        println!("Modded: {:?}", start.elapsed());
        for name in FILES {
            assert_eq!(
                fs::read(custom.join(name))?,
                fs::read(root.join("expected").join(name))?
            );
        }
        assert!(
            fs::read_dir(root.join("BI-step-backup"))?
                .flatten()
                .any(|e| fs::read(e.path().join(FILES[3])).as_deref().ok() == Some(prior.as_slice()))
        );
        assert_eq!(install(&root)?, 0);
        fs::write(&script, b"unrecognized script")?;
        assert!(install(&root).is_err());
        assert_eq!(fs::read(&script)?, b"unrecognized script");
        fs::write(&script, &prior)?;
        assert_eq!(install(&root)?, 1);
        assert_eq!(fs::read(&script)?, fs::read(root.join("expected").join(FILES[3]))?);
        fs::remove_file(&stamp)?;
        assert_eq!(install(&root)?, 0);
        assert_eq!(fs::read_dir(root.join("BI-step-backup"))?.count(), 4);
        Ok(())
    }
}
