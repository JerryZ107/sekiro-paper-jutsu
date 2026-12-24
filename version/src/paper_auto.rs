use std::{
    fs,
    io::Write,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const EMBEDDED_PATCHER: &str = include_str!("../../tools/patch_paper_params.ps1");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn run(game_dir: &Path) {
    // Exactly one writer per PARAM. Native startup stages paper with the skill edits.
    if crate::mod_path::managed(game_dir)
        || (game_dir.join("AshinaStep.exe").is_file() && game_dir.join("BI-native/pwsh.txt").is_file())
    {
        return;
    }
    let cfg = game_dir.join("battle_instinct.cfg");
    if !cfg.is_file() {
        return;
    }
    if let Err(err) = install(game_dir, &cfg) {
        log_status(game_dir, &format!("paper auto: {err:#}"));
    }
}

const PARAM: &str = "param/gameparam/gameparam.parambnd.dcx";
fn install(game_dir: &Path, cfg: &Path) -> anyhow::Result<()> {
    let param = crate::mod_path::directory(game_dir, PARAM)?;
    let existed = param.try_exists()?;
    let source = if existed { param.clone() } else { game_dir.join(PARAM) };
    // The patcher is a PowerShell + Add-Type startup (~1 s on this machine).
    // It used to run on every game launch even when neither the cfg nor the
    // param package had changed. A content fingerprint lets unchanged launches
    // skip that work while still reapplying immediately after either file or
    // the embedded patcher changes.
    let stamp_path = game_dir.join("battle_instinct_paper_auto.stamp");
    let fingerprint = patch_fingerprint(cfg, &source).ok_or_else(|| anyhow::anyhow!("无法读取纸人配置或基础 PARAM"))?;
    if existed && fs::read_to_string(&stamp_path).ok().as_ref() == Some(&fingerprint) {
        return Ok(());
    }
    let stage = game_dir.join(format!(
        "BI-paper-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    ));
    fs::create_dir(&stage)?;
    let result = (|| -> anyhow::Result<()> {
        let script = stage.join("paper.ps1");
        let pending = stage.join("pending.dcx");
        fs::write(
            &script,
            format!("\u{feff}{}", EMBEDDED_PATCHER.trim_start_matches('\u{feff}')),
        )?;
        let original = fs::read(&source)?;
        fs::write(&pending, &original)?;
        let status = Command::new("powershell.exe")
            .current_dir(game_dir)
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(
                fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(game_dir.join("battle_instinct_paper_auto.log"))?,
            )
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(script)
            .args(["-Apply", "-Auto", "-Lang", "zh", "-ParamFile"])
            .arg(&pending)
            .arg("-CfgFile")
            .arg(cfg)
            .status()?;
        anyhow::ensure!(status.success(), "paper patch failed: {status}");
        anyhow::ensure!(
            crate::mod_path::directory(game_dir, PARAM)? == param
                && patch_fingerprint(cfg, &source).as_ref() == Some(&fingerprint)
                && fs::read(&source)? == original,
            "合并期间配置或资源已改变"
        );
        if fs::read(&pending)? != original {
            fs::create_dir_all(param.parent().unwrap())?;
            if existed {
                let bak = param.with_extension(format!(
                    "dcx.bak-{}",
                    SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
                ));
                fs::File::create_new(&bak)?.write_all(&original)?;
                fs::rename(&pending, &param)?;
            } else {
                fs::hard_link(&pending, &param)?;
            }
        }
        if let Some(hash) = patch_fingerprint(cfg, &param) {
            fs::write(stamp_path, hash)?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(stage);
    result
}

fn patch_fingerprint(cfg: &Path, param: &Path) -> Option<String> {
    let cfg = fs::read(cfg).ok()?;
    let path = param.to_string_lossy();
    let param = fs::read(param).ok()?;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for chunk in [
        b"paper-auto-v2".as_slice(),
        path.as_bytes(),
        cfg.as_slice(),
        param.as_slice(),
        EMBEDDED_PATCHER.as_bytes(),
    ] {
        hash = fnv1a(hash, &(chunk.len() as u64).to_le_bytes());
        hash = fnv1a(hash, chunk);
    }
    Some(format!("{hash:016x}\n"))
}

fn fnv1a(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn log_status(game_dir: &Path, message: &str) {
    let path = game_dir.join("battle_instinct_paper_auto.log");
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = writeln!(file, "[{unix}] {message}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_paper_uses_active_folder_and_preserves_backup() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("bi-legacy-{}", std::process::id()));
        let param = dir.join("custom").join(PARAM);
        fs::create_dir_all(param.parent().unwrap())?;
        fs::write(dir.join("modengine.ini"), "modOverrideDirectory=\\custom")?;
        let cfg = dir.join("battle_instinct.cfg");
        fs::write(&cfg, "纸人上限功能: 开\n# paper cap fix：0\n纸人初始上限: 43")?;
        let base = include_bytes!("../../third_party/gameparam/gameparam.parambnd.dcx");
        fs::write(&param, base)?;
        install(&dir, &cfg)?;
        assert_eq!(fs::read(&param)?.as_slice(), base);
        fs::write(&cfg, "纸人上限功能: 0\n纸人上限功能：开\n纸人初始上限: 43")?;
        install(&dir, &cfg)?;
        let result = fs::read(&param)?;
        assert_ne!(result.as_slice(), base.as_slice());
        install(&dir, &cfg)?;
        assert_eq!(fs::read(&param)?, result);
        let backup = fs::read_dir(param.parent().unwrap())?
            .filter_map(Result::ok)
            .filter(|f| f.path() != param)
            .collect::<Vec<_>>();
        assert_eq!(backup.len(), 1);
        assert_eq!(fs::read(backup[0].path())?.as_slice(), base);
        assert!(!dir.join("mods").exists());
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn fingerprint_is_stable_and_tracks_file_content() {
        let dir = std::env::temp_dir().join(format!(
            "paper-auto-fingerprint-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("battle_instinct.cfg");
        let param = dir.join("gameparam.parambnd.dcx");
        fs::write(&cfg, "paper cap fix: on\n").unwrap();
        fs::write(&param, b"param-v1").unwrap();

        let first = patch_fingerprint(&cfg, &param).unwrap();
        assert_eq!(patch_fingerprint(&cfg, &param).unwrap(), first);

        fs::write(&param, b"param-v2").unwrap();
        assert_ne!(patch_fingerprint(&cfg, &param).unwrap(), first);

        let _ = fs::remove_dir_all(&dir);
    }
}
