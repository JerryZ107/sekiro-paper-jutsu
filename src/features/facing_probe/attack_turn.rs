//! Read-only BehaviorTurn trace for manual W and V6 attacks.
use super::{game, hook_util, wrap_pi};
use anyhow::{Result, ensure};
use std::sync::{
    OnceLock,
    atomic::{AtomicUsize, Ordering},
};

const LIMIT: usize = 0x1407DA8F0;
const PREFIX: &[u8] = &[
    0x48, 0x8b, 0xc4, 0x48, 0x89, 0x58, 0x10, 0x48, 0x89, 0x70, 0x18, 0x57, 0x48, 0x83, 0xec, 0x60, 0x41, 0x0f, 0x28,
    0x01,
];
const TICKS: u8 = 60;

#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct Angles([f32; 4]);
type Limit = unsafe extern "system" fn(*mut u8, *mut Angles, *const u8, *const Angles) -> *mut Angles;
static ORIGINAL: OnceLock<Limit> = OnceLock::new();
static SAMPLE: AtomicUsize = AtomicUsize::new(0);
static OWNER: AtomicUsize = AtomicUsize::new(0);

pub fn install() -> Result<()> {
    ensure!(super::ENABLED.load(Ordering::Acquire), "相机钩子不可用");
    ensure!(crate::hook_target_ready(LIMIT, PREFIX), "BehaviorTurn 指令不匹配");
    let trampoline = hook_util::create_hook_with_retry(LIMIT as _, detour as _, "ATTACK_TURN", false)?;
    ensure!(
        ORIGINAL
            .set(unsafe { std::mem::transmute::<*mut std::ffi::c_void, Limit>(trampoline) })
            .is_ok(),
        "转向钩子重复安装"
    );
    Ok(())
}

pub fn disarm() {
    OWNER.store(0, Ordering::Release);
}

#[derive(Default)]
pub struct Window {
    owner: usize,
    left: u8,
    mode: Mode,
}

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
enum Mode {
    #[default]
    Observe,
    Auto,
    ManualW,
}

impl Mode {
    fn next(self, edge: bool, auto: bool, forward: bool) -> Self {
        if forward {
            Self::ManualW
        } else if !edge {
            self
        } else if auto {
            Self::Auto
        } else {
            Self::Observe
        }
    }
}

impl Window {
    fn advance(&mut self, player: usize, start: bool) -> bool {
        if start {
            self.owner = player;
            self.left = TICKS;
        }
        if player == 0 || player != self.owner || self.left == 0 {
            self.left = 0;
            return false;
        }
        self.left -= 1;
        true
    }

    pub fn update(&mut self, allowed: bool, edge: bool, auto: bool, forward: bool, held: bool) -> bool {
        if !edge && self.left == 0 {
            return false;
        }
        let player = if allowed && super::can_realign() {
            game::player_ins().filter(|p| unsafe { *p.add(0x1070) == 0 })
        } else {
            None
        };
        let owner = player.unwrap_or_default() as usize;
        if !self.advance(owner, edge) {
            return false;
        }
        // A real W takes over even after the attack edge. Releasing it
        // cannot turn automatic aim back on in the same swing.
        self.mode = self.mode.next(edge, auto, forward);
        if self.mode == Mode::Observe {
            return false;
        }
        super::movement::attack(owner, self.mode == Mode::Auto);
        let id = SAMPLE.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        OWNER.store(owner, Ordering::Release);
        let camera = super::CAMERA.load(Ordering::Acquire);
        if camera != 0
            && let Some(physics) = game::player_physics(owner as *mut u8)
        {
            let yaw = unsafe { super::read_f32(camera + game::CAMERA_YAW_OFFSET) };
            let body = unsafe { super::read_f32(physics as usize + game::PHYSICS_ROTATION_OFFSET + 4) };
            log::info!(
                "ATTACK_V6 id={id} mode={:?} frame={} w={forward} held={held} camera={:.2} body={:.2} delta={:.2}",
                self.mode,
                TICKS - self.left,
                yaw.to_degrees(),
                body.to_degrees(),
                wrap_pi(yaw + std::f32::consts::PI - body).to_degrees()
            );
        }
        true
    }
}

pub(super) unsafe fn trace(ctrl: *mut u8) -> Option<usize> {
    let owner = OWNER.load(Ordering::Acquire);
    if owner != 0 && !ctrl.is_null() && unsafe { ctrl.add(0x10).cast::<usize>().read() } == owner {
        Some(SAMPLE.load(Ordering::Relaxed))
    } else {
        None
    }
}

unsafe extern "system" fn detour(
    turn: *mut u8,
    out: *mut Angles,
    frame: *const u8,
    input: *const Angles,
) -> *mut Angles {
    let original = ORIGINAL.get().expect("turn hook installed before enable");
    unsafe {
        if OWNER.load(Ordering::Acquire) == 0 || turn.is_null() {
            return original(turn, out, frame, input);
        }
        let ctrl = turn.add(0x20).cast::<*mut u8>().read();
        let Some(id) = trace(ctrl) else {
            return original(turn, out, frame, input);
        };
        let active = ctrl.add(0x250).cast::<*mut u8>().read() == turn;
        let forced = *turn.add(0x75) != 0;
        let raw = (*input).0[1].to_degrees();
        let dt = frame.add(8).cast::<f32>().read_unaligned();
        let result = original(turn, out, frame, input);
        let limited = (*out).0[1].to_degrees();
        let rate = if dt > 0. { limited / dt } else { 0. };
        log::info!(
            "ATTACK_V6 id={id} call=BehaviorTurn active={active} forced={forced} raw={raw:.2} limited={limited:.2} dt={dt:.5} deg_s={rate:.1}"
        );
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_w_wins_on_or_after_edge_until_next_attack() {
        assert_eq!(Mode::Observe.next(true, false, true), Mode::ManualW);
        let mode = Mode::Observe.next(true, true, false);
        assert_eq!(mode, Mode::Auto);
        assert_eq!(mode.next(false, false, false), Mode::Auto);
        let manual = mode.next(false, false, true);
        assert_eq!(manual, Mode::ManualW);
        assert_eq!(manual.next(false, false, false), Mode::ManualW);
        assert_eq!(manual.next(true, false, false), Mode::Observe);
        assert_eq!(manual.next(true, true, false), Mode::Auto);
    }

    #[test]
    fn tap_expires_and_interrupted_window_never_resumes() {
        let mut window = Window::default();
        assert!(window.advance(1, true));
        for _ in 1..60 {
            assert!(window.advance(1, false));
        }
        assert!(!window.advance(1, false));
        for other in [0, 2] {
            assert!(window.advance(1, true));
            assert!(!window.advance(other, false));
            assert!(!window.advance(1, false));
        }
    }
}
