use std::{
    error, fmt,
    sync::{
        Once,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use gilrs::{Axis, Button, EventType, Gilrs};
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, VIRTUAL_KEY, VK_W},
        WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
            SetWindowsHookExW, TranslateMessage, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
        },
    },
};

pub fn is_key_down(keycode: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(keycode.0.into()) as u16 & 0x8000 != 0 }
}

fn is_key_async_down(keycode: u16) -> bool {
    unsafe { GetAsyncKeyState(keycode as i32) as u16 & 0x8000 != 0 }
}

static PHYSICAL_W_DOWN: AtomicBool = AtomicBool::new(false);
static PHYSICAL_W_READY: AtomicBool = AtomicBool::new(false);
static INSTALL_W_TRACKER: Once = Once::new();

/// True when the low-level keyboard hook has been installed. Until then the
/// caller should fall back to `GetKeyState`.
pub fn physical_w_ready() -> bool {
    PHYSICAL_W_READY.load(Ordering::Acquire)
}

/// Physical W state, excluding synthetic `keybd_event` input. The combo
/// direction buffer must use this so a pre-turn injection is never mistaken
/// for a player direction input.
pub fn is_physical_w_down() -> bool {
    PHYSICAL_W_DOWN.load(Ordering::Acquire)
}

unsafe extern "system" fn physical_key_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if kb.vkCode == VK_W.0 as u32 && (kb.flags.0 & LLKHF_INJECTED.0) == 0 {
            match wparam.0 as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => PHYSICAL_W_DOWN.store(true, Ordering::Release),
                WM_KEYUP | WM_SYSKEYUP => PHYSICAL_W_DOWN.store(false, Ordering::Release),
                _ => {}
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Install a low-level keyboard hook on a dedicated message-loop thread. It
/// only observes physical W; synthetic events carry LLKHF_INJECTED and are
/// ignored by the tracker.
pub fn install_physical_w_tracker() {
    INSTALL_W_TRACKER.call_once(|| {
        let spawned = std::thread::Builder::new()
            .name("physical-w-tracker".into())
            .spawn(|| unsafe {
                match SetWindowsHookExW(WH_KEYBOARD_LL, Some(physical_key_hook), None, 0) {
                    Ok(_hook) => {
                        PHYSICAL_W_READY.store(true, Ordering::Release);
                        let mut msg = MSG::default();
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            let _ = TranslateMessage(&msg);
                            let _ = DispatchMessageW(&msg);
                        }
                    }
                    Err(error) => log::warn!("physical W tracker hook failed: {error:?}"),
                }
            });
        if let Err(error) = spawned {
            log::warn!("physical W tracker thread failed: {error:?}");
        }
    });
}

/// Some game action bits are short press pulses rather than held states.
/// Learn the physical key (or gamepad button) that produced an action edge so
/// that a combo can still verify that the first key remains held while the
/// tail is pressed.
pub struct KeyHoldTracker {
    down: [u64; 4],
    mapped: [u64; 4],
    /// Current gamepad button bitmask, refreshed once per frame by
    /// `set_gamepad_state`.
    gp_down: u32,
    /// Gamepad buttons learned at the last action edge.
    gp_mapped: u32,
}

impl KeyHoldTracker {
    pub const fn new() -> Self {
        Self {
            down: [0; 4],
            mapped: [0; 4],
            gp_down: 0,
            gp_mapped: 0,
        }
    }

    /// Refresh all physical key states and return keys that became down.
    pub fn update(&mut self) -> [u64; 4] {
        let mut snapshot = [0u64; 4];
        for vk in 8u16..=254 {
            if is_key_async_down(vk) {
                snapshot[(vk >> 6) as usize] |= 1u64 << (vk & 63);
            }
        }
        self.update_from_snapshot(snapshot)
    }

    fn update_from_snapshot(&mut self, snapshot: [u64; 4]) -> [u64; 4] {
        let mut newly_down = [0u64; 4];
        for index in 0..4 {
            newly_down[index] = snapshot[index] & !self.down[index];
            self.down[index] = snapshot[index];
        }
        newly_down
    }

    /// Remember the physical input(s) learned at a game-action edge. An empty
    /// keyboard edge with a gamepad edge switches the mapping to the gamepad
    /// buttons, and vice versa, so the hold check always follows the device
    /// that produced the current edge. An all-empty edge set keeps the
    /// previous mapping (for example a binding the mod cannot observe).
    pub fn learn(&mut self, newly_down: [u64; 4], gp_newly_down: u32) {
        let kb_edge = newly_down.iter().any(|bits| *bits != 0);
        if kb_edge {
            self.mapped = newly_down;
            self.gp_mapped = 0;
        } else if gp_newly_down != 0 {
            self.mapped = [0; 4];
            self.gp_mapped = gp_newly_down;
        }
    }

    /// Current gamepad button bitmask, refreshed once per frame from the
    /// `Gamepad` event pump.
    pub fn set_gamepad_state(&mut self, down: u32) {
        self.gp_down = down;
    }

    pub fn held(&self) -> bool {
        (0..4).any(|word| self.mapped[word] & self.down[word] != 0) || (self.gp_mapped & self.gp_down) != 0
    }

    pub fn clear(&mut self) {
        self.down = [0; 4];
        self.mapped = [0; 4];
        self.gp_down = 0;
        self.gp_mapped = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::KeyHoldTracker;

    fn key_bit(vk: u16) -> [u64; 4] {
        let mut bits = [0u64; 4];
        bits[(vk >> 6) as usize] = 1u64 << (vk & 63);
        bits
    }

    #[test]
    fn learned_key_tracks_physical_hold_and_release() {
        let mut tracker = KeyHoldTracker::new();
        let ctrl = key_bit(0x11);

        let newly_down = tracker.update_from_snapshot(ctrl);
        tracker.learn(newly_down, 0);
        assert!(tracker.held());

        tracker.update_from_snapshot([0; 4]);
        assert!(!tracker.held());

        tracker.update_from_snapshot(ctrl);
        assert!(tracker.held());
    }

    #[test]
    fn keyboard_edge_clears_the_gamepad_mapping() {
        let mut tracker = KeyHoldTracker::new();
        tracker.learn([0; 4], 1 << 5);
        tracker.set_gamepad_state(1 << 5);
        assert!(tracker.held());

        let ctrl = key_bit(0x11);
        let newly_down = tracker.update_from_snapshot(ctrl);
        tracker.learn(newly_down, 0);
        // The hold check now follows the keyboard mapping.
        assert!(tracker.held());
        // Gamepad button still physically down, but must no longer count once
        // the keyboard key is released.
        tracker.update_from_snapshot([0; 4]);
        assert!(!tracker.held());
    }

    #[test]
    fn gamepad_edge_learns_and_tracks_button_hold() {
        let mut tracker = KeyHoldTracker::new();
        // No keyboard key moved, but a gamepad button had a press edge.
        tracker.update_from_snapshot([0; 4]);
        tracker.learn([0; 4], 1 << 17);
        tracker.set_gamepad_state(1 << 17);
        assert!(tracker.held());

        tracker.set_gamepad_state(0);
        assert!(!tracker.held());
    }

    #[test]
    fn empty_edge_keeps_the_previous_mapping() {
        let mut tracker = KeyHoldTracker::new();
        tracker.learn([0; 4], 1 << 17);
        tracker.set_gamepad_state(1 << 17);
        // An unobservable edge (no keyboard, no gamepad event) must not wipe
        // the learned mapping.
        tracker.learn([0; 4], 0);
        assert!(tracker.held());
    }
}

const RECONNECT_POLL_INTERVAL: Duration = Duration::from_millis(500);

pub struct Gamepad {
    girls: Gilrs,
    connected: bool,
    left_pos: (f32, f32),
    last_reconnect_poll: Instant,
    /// Bitmask of currently-held logical buttons (`Button as u32` = bit index).
    buttons: u32,
    /// Buttons with a press edge in the latest event pump, cleared on read.
    new_buttons: u32,
}

impl Gamepad {
    pub fn new() -> Result<Self, Error> {
        let girls = Gilrs::new()?;
        let connected = girls.gamepads().next().is_some();
        log::debug!("gamepad: gilrs init, connected_at_start={connected}");
        let gamepad = Self {
            girls,
            connected,
            left_pos: (0.0, 0.0),
            last_reconnect_poll: Instant::now(),
            buttons: 0,
            new_buttons: 0,
        };
        Ok(gamepad)
    }

    pub fn get_left_pos(&mut self) -> Option<(f32, f32)> {
        // Keyboard-only players should not pay for a full HID event pump every
        // frame. When no pad is connected, poll for reconnects at a low rate;
        // once connected, keep draining events normally.
        if !self.connected {
            if self.last_reconnect_poll.elapsed() < RECONNECT_POLL_INTERVAL {
                return None;
            }
            self.last_reconnect_poll = Instant::now();
            while let Some(event) = self.girls.next_event() {
                if matches!(event.event, EventType::Connected) {
                    self.connected = true;
                }
            }
            if !self.connected {
                return None;
            }
        }

        while let Some(event) = self.girls.next_event() {
            match event.event {
                EventType::Connected => {
                    if !self.connected {
                        log::debug!("gamepad: connected (poll)");
                    }
                    self.connected = true;
                }
                EventType::Disconnected => {
                    self.connected = self.girls.gamepads().next().is_some();
                    self.last_reconnect_poll = Instant::now();
                    if !self.connected {
                        log::debug!("gamepad: disconnected");
                        self.buttons = 0;
                        self.new_buttons = 0;
                    }
                }
                EventType::AxisChanged(Axis::LeftStickX, value, _code) => self.left_pos.0 = value,
                EventType::AxisChanged(Axis::LeftStickY, value, _code) => self.left_pos.1 = value,
                EventType::ButtonPressed(btn, _code) => {
                    let bit = button_bit(btn);
                    self.buttons |= bit;
                    self.new_buttons |= bit;
                }
                EventType::ButtonReleased(btn, _code) => self.buttons &= !button_bit(btn),
                _ => (),
            }
        }
        if self.connected { Some(self.left_pos) } else { None }
    }

    /// Bitmask of buttons held after the latest event pump.
    pub fn buttons_held(&self) -> u32 {
        self.buttons
    }

    /// Buttons that had a press edge in this frame's event pump, then cleared.
    /// Read once per frame immediately after `get_left_pos` so the result is the
    /// exact same-frame edge, mirroring the keyboard snapshot's `newly_down`.
    pub fn take_new_buttons(&mut self) -> u32 {
        let bits = self.new_buttons;
        self.new_buttons = 0;
        bits
    }
}

#[inline]
fn button_bit(btn: Button) -> u32 {
    1u32 << (btn as u32).min(31)
}

#[derive(Debug)]
pub enum Error {
    NotImplemented,
    InvalidAxisToBtn,
    Other(#[allow(unused)] Box<dyn error::Error + Send + Sync + 'static>),
}

impl error::Error for Error {}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotImplemented => f.write_str("Gilrs does not support current platform."),
            Error::InvalidAxisToBtn => {
                f.write_str("Either `pressed ≤ released` or one of values is outside [0.0, 1.0] range.")
            }
            Error::Other(e) => e.fmt(f),
        }
    }
}

impl From<gilrs::Error> for Error {
    fn from(value: gilrs::Error) -> Self {
        match value {
            gilrs::Error::NotImplemented(_dummy) => Self::NotImplemented,
            gilrs::Error::InvalidAxisToBtn => Self::InvalidAxisToBtn,
            gilrs::Error::Other(error) => Self::Other(error),
            _ => todo!(),
        }
    }
}
