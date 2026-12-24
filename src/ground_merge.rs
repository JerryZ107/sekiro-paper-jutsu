use anyhow::{Result, ensure};

pub(crate) const GROUND_STEP: &str = include_str!("ground_step.hks");

// Only exchange the unlocked body. Keep custom events after the selectors,
// true lock-on, no-direction steps and the independent Ashina branch intact.
pub(crate) fn merge_ground_step(source: &str, enabled: bool) -> Result<Option<String>> {
    const MARK: &str = "-- BI camera-relative ground step";
    const HEADER: &str = "function _fireGroundStep(current_hkb_state)";
    let marked = source.contains(MARK);
    if !marked && !enabled {
        return Ok(None);
    }
    ensure!(
        source.matches(HEADER).count() == 1 && source.matches(MARK).count() <= 1,
        "垫步脚本入口缺失或重复，已停止合并"
    );
    let start = source.find(HEADER).unwrap();
    let body = source[start..].split("\nend").next().unwrap();
    let nl = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let original = format!("        stickAngle = 0{nl}        stickLevel = hkbGetVariable(\"MoveSpeedLevel\")");
    let patched = GROUND_STEP.trim_end().replace("\r\n", "\n").replace('\n', nl);
    // Migrate only the exact previous fragment, never another mod's variant.
    let legacy = include_str!("ground_step_v5.hks")
        .trim_end()
        .replace("\r\n", "\n")
        .replace('\n', nl);
    let upgrade = marked && body.contains(&legacy);
    let expected = if upgrade {
        &legacy
    } else if marked {
        &patched
    } else {
        &original
    };
    let pattern = format!(
        "{nl}    else{nl}{expected}{nl}    end{nl}    _set4DirStepDir(stickAngle, stickLevel){nl}    _set4DirStepTilt(stickAngle)"
    );
    ensure!(
        (body.contains("if env(1118) == TRUE then") || body.contains("if env(IsLockedOn) == TRUE then"))
            && body.matches(&pattern).count() == 1,
        "未锁定垫步分支与现有 Mod 冲突，已停止合并"
    );
    if enabled == marked && !upgrade {
        return Ok(None);
    }
    let pos = start + body.find(&pattern).unwrap() + nl.len() * 2 + "    else".len();
    let mut result = source.to_owned();
    result.replace_range(pos..pos + expected.len(), if enabled { &patched } else { &original });
    Ok(Some(result))
}
