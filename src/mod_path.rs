//! Shared by both legacy DLLs. Managed installs use the installer transaction.
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

pub(crate) fn managed(game: &Path) -> bool {
    [
        "BI-Setup.exe",
        "BI-install.json",
        "BI-data/install.json",
        "BI-data/watch.txt",
        "BI-data/ids.txt",
    ]
    .iter()
    .any(|name| game.join(name).is_file())
}

pub(crate) fn directory(game: &Path, file: &str) -> Result<PathBuf> {
    let path = game.join("modengine.ini");
    let ini = if !path.try_exists()? {
        "modOverrideDirectory=mods".to_owned()
    } else {
        let raw = fs::read(path)?;
        if let Some(bytes) = raw.strip_prefix(&[0xff, 0xfe]) {
            ensure!(bytes.len() % 2 == 0, "invalid UTF-16 INI");
            String::from_utf16(
                &bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(u16::from_le_bytes)
                    .collect::<Vec<_>>(),
            )?
        } else {
            String::from_utf8(raw)?
        }
    };
    let mut section = "";
    let mut found = None;
    for line in ini.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if let Some(header) = line.strip_prefix('[').and_then(|s| s.split_once(']')) {
            section = header.0.trim();
            continue;
        }
        if !section.is_empty() && !section.eq_ignore_ascii_case("files") {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        if !matches!(
            key.as_str(),
            "loaduxmfiles" | "usemodoverridedirectory" | "modoverridedirectory"
        ) {
            continue;
        }
        let value = value.trim();
        let value = if let Some(v) = value.strip_prefix('"') {
            let (v, tail) = v.split_once('"').context("unclosed quoted setting")?;
            ensure!(
                tail.trim().is_empty() || tail.trim().starts_with([';', '#']),
                "invalid setting"
            );
            v
        } else {
            value.split([';', '#']).next().unwrap().trim()
        };
        match key.as_str() {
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

#[test]
fn active_directory_uses_files_section_and_utf16() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("bi-ini-{}", std::process::id()));
    fs::create_dir(&dir)?;
    assert_eq!(directory(&dir, "a")?, dir.join("mods/a"));
    let text = "\u{feff}[other]\nmodOverrideDirectory=wrong\n[files]\nmodOverrideDirectory=\"\\个人包\" ; comment";
    fs::write(
        dir.join("modengine.ini"),
        text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>(),
    )?;
    assert_eq!(directory(&dir, "a")?, dir.join("个人包/a"));
    fs::remove_dir_all(dir)?;
    Ok(())
}
