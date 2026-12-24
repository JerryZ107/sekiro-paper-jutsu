//! Local virtual target for the normal unlocked PadManipulator path on 1.06.
//! A directional step aligns body yaw once, just before native aim samples it.
//! No real target, camera or lock flags are written by the mod.
use super::{game, hook_util, wrap_pi};
use anyhow::{Result, ensure};
use std::sync::{
    OnceLock,
    atomic::{AtomicU32, AtomicUsize, Ordering},
};

const FREE: usize = 0x1407F0F50;
const AIM: usize = 0x1407F1710;
const POSITION: usize = 0x1407DCF20;
const HEIGHT: usize = 0x1409EFB70;
const FREE_PREFIX: &[u8] = &[
    0x48, 0x8b, 0xc4, 0x48, 0x89, 0x58, 0x10, 0x55, 0x56, 0x57, 0x48, 0x8d, 0x68, 0xb8, 0x48, 0x81,
];
const AIM_PREFIX: &[u8] = &[
    0x4c, 0x8b, 0xdc, 0x55, 0x56, 0x57, 0x49, 0x8d, 0x6b, 0xb1, 0x48, 0x81, 0xec, 0, 1, 0,
];
const POSITION_PREFIX: &[u8] = &[
    0x40, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x41, 0x10, 0x48, 0x8b, 0xda,
];
const HEIGHT_PREFIX: &[u8] = &[
    0x48, 0x8b, 0x81, 0xf8, 0x1f, 0, 0, 0x48, 0x8b, 0x48, 0x68, 0xe9, 0xb0, 0xfb, 0x1c, 0,
];

#[repr(C, align(16))]
struct Point([f32; 4]);

type Free = unsafe extern "system" fn(*mut u8, f32, *mut u8, *mut u8);
type Aim = unsafe extern "system" fn(*mut u8, f32, *mut u8, *mut u8, *const Point, u8);
type Position = unsafe extern "system" fn(*mut u8, *mut Point) -> *mut Point;
type Height = unsafe extern "system" fn(*mut u8) -> f32;
static ORIGINAL: OnceLock<Free> = OnceLock::new();
static PLAYER: AtomicUsize = AtomicUsize::new(0);
static STEP_PENDING: AtomicUsize = AtomicUsize::new(0);
static INPUTS: AtomicU32 = AtomicU32::new(0);
static SAMPLES: AtomicU32 = AtomicU32::new(0);

pub fn install() -> Result<()> {
    ensure!(super::ENABLED.load(Ordering::Acquire), "相机钩子不可用");
    for (address, prefix) in [
        (FREE, FREE_PREFIX),
        (AIM, AIM_PREFIX),
        (POSITION, POSITION_PREFIX),
        (HEIGHT, HEIGHT_PREFIX),
    ] {
        ensure!(
            crate::hook_target_ready(address, prefix),
            "虚拟锁定指令不匹配 {address:#x}"
        );
    }
    let trampoline = hook_util::create_hook_with_retry(FREE as _, detour as *mut _, "movement virtual lock v6", false)?;
    ensure!(
        ORIGINAL
            .set(unsafe { std::mem::transmute::<*mut std::ffi::c_void, Free>(trampoline) })
            .is_ok(),
        "移动钩子重复安装"
    );
    Ok(())
}

pub fn disarm() {
    PLAYER.store(0, Ordering::Release);
    STEP_PENDING.store(0, Ordering::Release);
}

// Each attack tick either yields completely to native input or uses V6's
// live camera point. Never carry a directional step snap into an attack.
pub(super) fn attack(owner: usize, auto: bool) {
    STEP_PENDING.store(0, Ordering::Release);
    PLAYER.store(if auto { owner } else { 0 }, Ordering::Release);
}

pub fn input(allowed: bool, held: u16, dodge: bool) -> bool {
    if ORIGINAL.get().is_none() || super::realign_disabled() {
        return false;
    }
    let Some(player) = game::player_ins() else { return false };
    let locked = unsafe { *player.add(0x1070) != 0 };
    let n = INPUTS.fetch_add(1, Ordering::Relaxed);
    if dodge || n < 6 || n % 30 == 0 {
        log::info!(
            "MOVE_V6 input={n} allowed={allowed} held={held:#x} step={dodge} locked={locked} virtual_calls={}",
            SAMPLES.load(Ordering::Relaxed)
        );
    }
    if allowed && !locked && super::can_realign() {
        if dodge {
            STEP_PENDING.store(player as usize, Ordering::Release);
        }
        PLAYER.store(player as usize, Ordering::Release);
        return true;
    }
    false
}

fn virtual_point(origin: Point, height: f32, camera: f32) -> Option<Point> {
    // Engine yaw = atan2(dx, dz) + PI. Camera yaw already includes this
    // half-turn relative to the body's forward, so use it without adding PI.
    let [x, y, z, w] = origin.0;
    let (dx, dz) = camera.sin_cos();
    let goal = Point([x + 10.0 * dx, y + height, z + 10.0 * dz, w]);
    goal.0.iter().all(|v| v.is_finite()).then_some(goal)
}

fn eligible(armed: usize, owner: usize, locked: bool, free: bool) -> bool {
    armed != 0 && armed == owner && !locked && free
}

fn step_yaw(previous: f32, camera: f32) -> Option<f32> {
    let target = wrap_pi(camera + std::f32::consts::PI);
    (previous.is_finite() && target.is_finite()).then_some(target)
}

unsafe fn target(ctrl: *mut u8) -> Option<(Point, f32, Option<f32>)> {
    let armed = PLAYER.load(Ordering::Acquire);
    if armed == 0 || ctrl.is_null() {
        return None;
    }
    unsafe {
        let player = ctrl.add(0x10).cast::<*mut u8>().read();
        if player.is_null() || !eligible(armed, player as usize, *player.add(0x1070) != 0, *ctrl.add(0x2d1) != 0) {
            return None;
        }
        let camera = super::CAMERA.load(Ordering::Acquire);
        if camera == 0 {
            return None;
        }
        let physics = game::player_physics(player)?;
        let yaw = super::read_f32(camera + game::CAMERA_YAW_OFFSET);
        let position = std::mem::transmute::<usize, Position>(POSITION);
        let height = std::mem::transmute::<usize, Height>(HEIGHT);
        let mut origin = Point([0.; 4]);
        position(ctrl, &mut origin);
        let point = virtual_point(origin, height(player), yaw)?;
        // Consume only on this player's free-movement pass. Both the target
        // and the yaw use the same camera sample, with no multi-frame hold.
        let before = if STEP_PENDING
            .compare_exchange(armed, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            let slot = physics.add(game::PHYSICS_ROTATION_OFFSET + 4).cast::<f32>();
            let previous = slot.read_unaligned();
            let facing = step_yaw(previous, yaw)?;
            slot.write_unaligned(facing);
            Some(wrap_pi(facing - previous))
        } else {
            None
        };
        Some((point, yaw, before))
    }
}

// 0x1407F0C76 and 0x1407F0CD3 share the first four arguments. The latter
// accepts a caller-owned float4 and a sixth argument enabling local aim even
// when ChrIns+1070 is zero (0x1407F183A). The point lives only for this call.
unsafe extern "system" fn detour(man: *mut u8, dt: f32, ctrl: *mut u8, pad: *mut u8) {
    let Some(original) = ORIGINAL.get() else { return };
    unsafe {
        let trace = super::attack_turn::trace(ctrl);
        let Some((point, yaw, before)) = target(ctrl) else {
            original(man, dt, ctrl, pad);
            if let Some(id) = trace {
                log::info!("ATTACK_V6 id={id} call=Free turn={:.2} move=({:.2},{:.2})",
                    man.add(0x24).cast::<f32>().read().to_degrees(),
                    man.add(0x10).cast::<f32>().read(), man.add(0x18).cast::<f32>().read());
            }
            return;
        };
        let aim = std::mem::transmute::<usize, Aim>(AIM);
        aim(man, dt, ctrl, pad, &point, 1);
        if let Some(id) = trace {
            let angle = man.add(0x44).cast::<f32>().read();
            log::info!("ATTACK_V6 id={id} call=Aim camera={:.2} error={:.2} turn={:.2}",
                yaw.to_degrees(), wrap_pi(angle - yaw - std::f32::consts::PI).to_degrees(),
                man.add(0x24).cast::<f32>().read().to_degrees());
            return;
        }
        let n = SAMPLES.fetch_add(1, Ordering::Relaxed);
        if before.is_some() || n < 8 || n % 15 == 0 || super::LOG_ENABLED.load(Ordering::Relaxed) {
            let read = |offset| man.add(offset).cast::<f32>().read();
            if let Some(delta) = before {
                log::info!(
                    "STEP_SYNC before={:.1} remaining={:.1}",
                    delta.to_degrees(),
                    read(0x24).to_degrees()
                );
            }
            let error = wrap_pi(read(0x44) - yaw - std::f32::consts::PI);
            log::info!(
                "MOVE_V6 virtual={n} aim_error={:.2} turn={:.1} move_angle={:.1} move=({:.2},{:.2})",
                error.to_degrees(),
                read(0x24).to_degrees(),
                read(0x43c).to_degrees(),
                read(0x10),
                read(0x18)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};
    #[test]
    fn step_snap_uses_latest_camera_even_across_wrap() {
        for camera in [-PI, -0.01, 0.01, PI, FRAC_PI_2] {
            let yaw = step_yaw(-2.4, camera).unwrap();
            assert!(wrap_pi(yaw - camera - PI).abs() < 1e-5);
        }
        assert!(step_yaw(f32::NAN, 0.).is_none());
        assert!(step_yaw(0., f32::INFINITY).is_none());
    }
    #[test]
    fn target_tracks_horizontal_camera_and_matches_native_yaw() {
        for yaw in [0., FRAC_PI_2, -FRAC_PI_2, PI, -PI, 0.8] {
            let point = virtual_point(Point([12., 3., -17., 1.]), 1.6, yaw).unwrap();
            let [x, y, z, w] = point.0;
            assert_eq!((y, w), (4.6, 1.));
            assert!(((x - 12.).hypot(z + 17.) - 10.).abs() < 1e-5);
            let native = (x - 12.).atan2(z + 17.) + PI;
            assert!(wrap_pi(native - (yaw + PI)).abs() < 1e-5);
        }
        assert!(virtual_point(Point([0.; 4]), 0., f32::NAN).is_none());
        assert!(virtual_point(Point([0.; 4]), f32::INFINITY, 0.).is_none());
    }
    #[test]
    fn virtual_lock_yields_to_real_locks_and_other_owners() {
        assert!(eligible(1, 1, false, true));
        assert!(!eligible(0, 0, false, true));
        assert!(!eligible(1, 2, false, true));
        assert!(!eligible(1, 1, true, true));
        assert!(!eligible(1, 1, false, false));
    }
}
