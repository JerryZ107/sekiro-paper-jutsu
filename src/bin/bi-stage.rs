//! Transform only installer staging copies.
#[path = "../ground_merge.rs"]
mod ground_merge;
#[path = "../skill_gfx.rs"]
mod skill_gfx;
#[allow(dead_code)]
#[path = "../skill_layout.rs"]
mod skill_layout;

use anyhow::{Context, Result, ensure};
use std::{fs, path::PathBuf};

fn main() -> Result<()> {
    let root = PathBuf::from(std::env::args_os().nth(1).context("missing staging folder")?);
    for (file, patch) in [
        (
            "02_200_mainmenu.gfx",
            skill_gfx::transform as fn(&[u8], bool) -> Result<Vec<u8>>,
        ),
        ("02_202_equipweaponselect.gfx", skill_gfx::transform_picker),
    ] {
        let path = root.join("menu").join(file);
        let merged = patch(&fs::read(&path)?, true)?;
        ensure!(patch(&merged, true)? == merged, "invalid GFX merge");
        fs::write(path, merged)?;
    }
    let path = root.join("action/script/c0000_transition.hks");
    if let Some(out) = ground_merge::merge_ground_step(&fs::read_to_string(&path)?, true)? {
        fs::write(path, out)?;
    }
    Ok(())
}
