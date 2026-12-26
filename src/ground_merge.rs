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

// Only adjust the locked branches for a normal ground jump and ground step.
// Channel 23 alone means the last target-manager update applied a virtual lock.
// Channel 22 belongs to Ashina sidesteps, which must retain their own routing.
pub(crate) fn merge_camera_actions(source: &str) -> Result<Option<String>> {
    let mut out = merge_ground_step(source, false)?.unwrap_or_else(|| source.to_owned());
    let nl = if out.contains("\r\n") { "\r\n" } else { "\n" };
    for (kind, before, native) in [
        ("jump", "            local stickAngle = hkbGetVariable(\"JumpAngle\")\n            local stickLevel = 0",
         "                stickLevel = hkbGetVariable(\"JumpStickLevel\")"),
        ("step", "function _fireGroundStep(current_hkb_state)",
         "            stickAngle = hkbGetVariable(\"KickAngle\")\n            stickLevel = hkbGetVariable(\"KickStickLevel\")"),
    ] {
        let header = before.replace('\n', nl);
        ensure!(out.matches(&header).count() == 1, "朝向补丁入口冲突: {kind}");
        let start = out.find(&header).unwrap();
        let body = out[start..].split("\nend").next().unwrap();
        let indent = if kind == "jump" { "                " } else { "            " };
        let marker = format!("-- BI pseudo-lock {kind}");
        let old = format!("{indent}act(2019){nl}{}", native.replace('\n', nl));
        let branch = format!(
            "{old}{nl}{indent}{marker}{nl}{indent}if env(1108, 23) > 0 and env(1108, 22) <= 0 and env(1108, 24) <= 0 then{nl}{indent}    stickLevel = hkbGetVariable(\"MoveSpeedLevel\"){nl}{indent}    stickAngle = 0{nl}{indent}    if stickLevel > 0 then{nl}{indent}        stickAngle = hkbGetVariable(\"MoveAngle\"){nl}{indent}    end{nl}{indent}end"
        );
        let tail = if kind == "jump" { format!("{nl}            else") } else { format!("{nl}        end") };
        let guard = if kind == "jump" {
            format!("{header}{nl}            if env(1118) == TRUE then{nl}")
        } else {
            format!("        else{nl}")
        };
        let expected = format!("{guard}{old}{tail}");
        let replacement = format!("{guard}{branch}{tail}");
        if out.contains(&marker) {
            ensure!(out.matches(&marker).count() == 1 && body.matches(&replacement).count() == 1,
                    "已有朝向补丁被修改: {kind}");
        } else {
            ensure!(body.matches(&expected).count() == 1, "朝向动作分支冲突: {kind}");
            let pos = start + body.find(&expected).unwrap();
            out.replace_range(pos..pos + expected.len(), &replacement);
        }
    }
    Ok((out != source).then_some(out))
}

#[cfg(test)]
mod camera_tests {
    use super::*;

    #[test]
    fn camera_actions_upgrade_and_preserve_custom_events() -> Result<()> {
        for nl in ["\n", "\r\n"] {
            let base = include_str!("../third_party/ashina_step/action/script/c0000_transition.hks")
                .replace("\r\n", "\n").replace('\n', nl).replace("W_GroundStep", "CustomStep");
            let legacy = merge_ground_step(&base, true)?.unwrap();
            let new = merge_camera_actions(&legacy)?.unwrap();
            assert_eq!(merge_camera_actions(&base)?.unwrap(), new);
            assert!(merge_camera_actions(&new)?.is_none());
            assert_eq!(new.matches("-- BI pseudo-lock").count(), 2);
            assert!(new.contains("CustomStep"));
            assert!(!new.contains("-- BI camera-relative ground step"));
            assert!(merge_camera_actions(&new.replace("env(1108, 23)", "other()")).is_err());
            assert!(merge_camera_actions(&base.replace("KickAngle", "custom")).is_err());
            assert!(merge_camera_actions(&base.replace("JumpStickLevel", "custom")).is_err());
        }
        Ok(())
    }
}
