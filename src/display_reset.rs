//! Deliver a single size pair on the game window thread, outside Present.
use std::{
    path::Path,
    sync::OnceLock,
    sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst},
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

static START: OnceLock<Instant> = OnceLock::new();
static MSG_ID: AtomicU32 = AtomicU32::new(0);
static STATE: AtomicU64 = AtomicU64::new(0);
const WAIT: u64 = 1;
const POSTED: u64 = 2;

pub fn arm(dir: &Path) {
    if ["disable_d2.enable", "disable_auto_alt_tab.enable"]
        .iter()
        .any(|n| dir.join(n).is_file())
    {
        log::warn!("display reset: disabled");
        return;
    }
    let id = unsafe { RegisterWindowMessageW(w!("SpiritJutsu.SizePair.v1")) };
    if id == 0 {
        log::error!("display reset: message registration failed");
        return;
    }
    MSG_ID.store(id, SeqCst);
    START.get_or_init(Instant::now);
    STATE.store(WAIT, SeqCst);
    log::warn!("display reset: armed; one size pair after 10s of gameplay");
}

fn eligible(hwnd: HWND) -> bool {
    let mut pid = 0;
    let mut class = [0u16; 128];
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let len = GetClassNameW(hwnd, &mut class);
        pid == std::process::id()
            && len > 0
            && class[..len as usize].iter().copied().eq("CSclass".encode_utf16())
            && GetForegroundWindow() == hwnd
            && !IsIconic(hwnd).as_bool()
            && IsWindowVisible(hwnd).as_bool()
    }
}

pub fn tick() {
    let state = STATE.load(SeqCst);
    if state == 0 || state == POSTED {
        return;
    }
    let Some(start) = START.get() else { return };
    let now = start.elapsed().as_micros() as u64;
    if state == WAIT {
        if crate::game::player_chr_data_module().is_some() {
            let _ = STATE.compare_exchange(WAIT, now + 10_000_000, SeqCst, SeqCst);
        }
        return;
    }
    if now < state {
        return;
    }
    if now > state + 30_000_000 {
        STATE.store(0, SeqCst);
        return;
    }
    let hwnd = unsafe { GetForegroundWindow() };
    if !eligible(hwnd) || crate::ui::overlay_open() || crate::game::player_chr_data_module().is_none() {
        return;
    }
    if STATE.compare_exchange(state, POSTED, SeqCst, SeqCst).is_ok() {
        if let Err(e) = unsafe { PostMessageW(hwnd, MSG_ID.load(SeqCst), WPARAM(0), LPARAM(0)) } {
            STATE.store(0, SeqCst);
            log::error!("display reset: post failed: {e}");
        }
    }
}

fn pair(rect: RECT) -> Option<[(WPARAM, LPARAM); 2]> {
    let width = u16::try_from(rect.right.checked_sub(rect.left)?).ok()?;
    let height = u16::try_from(rect.bottom.checked_sub(rect.top)?).ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    Some([
        (WPARAM(SIZE_MINIMIZED as usize), LPARAM(0)),
        (
            WPARAM(SIZE_RESTORED as usize),
            LPARAM((height as isize) << 16 | width as isize),
        ),
    ])
}

pub fn dispatch(hwnd: HWND, msg: u32) -> bool {
    if msg < 0xc000 || msg != MSG_ID.load(SeqCst) {
        return false;
    }
    if STATE.compare_exchange(POSTED, 0, SeqCst, SeqCst).is_err() {
        return true;
    }
    let mut rect = RECT::default();
    if !eligible(hwnd) || crate::ui::overlay_open() || unsafe { GetClientRect(hwnd, &mut rect) }.is_err() {
        return true;
    }
    let Some(events) = pair(rect) else {
        return true;
    };
    // Both messages run synchronously. Never wait for input ticks while logically minimized.
    for (wp, lp) in events {
        unsafe { SendMessageW(hwnd, WM_SIZE, wp, lp) };
    }
    log::warn!(
        "display reset: size pair delivered {}x{} foreground_visible={}",
        rect.right,
        rect.bottom,
        eligible(hwnd)
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn minimize_then_restore_client_size() {
        let p = pair(RECT {
            right: 2560,
            bottom: 1600,
            ..Default::default()
        })
        .unwrap();
        assert_eq!((p[0].0.0, p[0].1.0), (1, 0));
        assert_eq!((p[1].0.0, p[1].1.0), (0, 0x06400a00));
        assert!(pair(RECT::default()).is_none());
        assert!(
            pair(RECT {
                right: 65536,
                bottom: 1,
                ..Default::default()
            })
            .is_none()
        );
    }
}
