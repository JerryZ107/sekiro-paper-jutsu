use windows::{
    Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW},
    core::PCWSTR,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The file write succeeded, but the running process loaded the old player
/// animation table. This is confirmed by the runtime resource probe.
pub(super) fn sidestep_ineffective_this_session() {
    let title = wide("魄术 · 侧身提示");
    let text = wide(
        "检测到侧身在本次启动中没有生效。\n\n\
         原因：新 mod 覆盖了动作文件，后台修补完成时游戏已经加载了旧的动作资源；\
         本次进程使用的是旧缓存，不会热切换。\n\n\
         修补已成功写入，将在下次启动游戏时生效。\n\
         无需关闭电脑，也不用重装；正常退出游戏后再启动即可。",
    );
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR::from_raw(text.as_ptr()),
            PCWSTR::from_raw(title.as_ptr()),
            MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND,
        );
    }
}

/// Called from the startup worker only when the append actually failed.
/// A successful late write is not a confirmed failure for this session, so it stays log-only.
pub(super) fn sidestep_append_failed(reason: &str) {
    let title = wide("魄术 · 侧身提示");
    let text = wide(&format!(
        "侧身在本次启动中未生效：后台增量追加失败，没有成功写入。\n\n\
         原因：{reason}\n\n\
         这不代表下次启动一定会恢复；请把本次安装的新 mod 或报错信息对照一下，\
         解决后重新启动游戏再试。\n\n\
         详细记录见 battle_instinct_step.log 和 battle_instinct.log。"
    ));
    // This blocks only the startup worker, never the game thread.
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR::from_raw(text.as_ptr()),
            PCWSTR::from_raw(title.as_ptr()),
            MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND,
        );
    }
}

pub(super) fn restart_required(loader: bool) {
    let title = wide("魄术 · SPIRIT JUTSU");
    let text = wide(if loader {
        "已修复加载器或 modengine.ini，请重新启动游戏以生效。"
    } else {
        "已合并游戏资源，当前进程可能已读取旧文件。请重新启动游戏以启用更新后的技能和菜单。"
    });
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR::from_raw(text.as_ptr()),
            PCWSTR::from_raw(title.as_ptr()),
            MB_OK | MB_SETFOREGROUND,
        );
    }
}

pub(super) fn merge_failed(reason: &str) {
    let title = wide("魄术 · SPIRIT JUTSU");
    let text = wide(&format!(
        "自动合并已停止 / Automatic merge stopped.\n{reason}\nBI-setup.log"
    ));
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR::from_raw(text.as_ptr()),
            PCWSTR::from_raw(title.as_ptr()),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
        );
    }
}
