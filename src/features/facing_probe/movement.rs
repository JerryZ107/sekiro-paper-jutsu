//! Local virtual target for the normal unlocked PadManipulator path on 1.06.
//! A directional step aligns body yaw once, just before native aim samples it.
//! No real target, camera or lock flags are written by the mod.
use super::{game, hook_util, wrap_pi};
use anyhow::{Result, ensure};
use std::sync::{
    Mutex, OnceLock,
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
#[derive(Clone, Copy)]
struct Point([f32; 4]);

struct Anchor {
    owner: usize,
    camera: usize,
    yaw: f32,
    point: Point,
    last: Point,
}

static ANCHOR: Mutex<Option<Anchor>> = Mutex::new(None);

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
    let trampoline = hook_util::create_hook_with_retry(FREE as _, detour as *mut _, "movement virtual lock v7", false)?;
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
    // Keep the world point across neutral input, but never across a real lock.
    let mut anchor = ANCHOR.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(a) = anchor.as_ref() {
        let valid = game::player_ins().is_some_and(|p| {
            p as usize == a.owner && unsafe { *p.add(0x1070) == 0 }
        });
        if !valid || a.camera != super::CAMERA.load(Ordering::Acquire) || crate::ui::overlay_open() {
            *anchor = None;
        }
    }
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
            "MOVE_V7 input={n} allowed={allowed} held={held:#x} step={dodge} locked={locked} virtual_calls={}",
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

fn fixed_target(
    state: &mut Option<Anchor>, owner: usize, camera: usize, origin: Point, height: f32, yaw: f32,
) -> Option<(Point, f32)> {
    if !yaw.is_finite() || !height.is_finite() || !origin.0.iter().all(|v| v.is_finite()) {
        *state = None;
        return None;
    }
    let [x, y, z, _] = origin.0;
    // Compare against the angle at placement so slow turns accumulate.
    // Replant before crossing the centre or after a teleport.
    if let Some(a) = state {
        let dx = a.point.0[0] - x;
        let dz = a.point.0[2] - z;
        let [lx, ly, lz, _] = a.last.0;
        if a.owner == owner && a.camera == camera
            && wrap_pi(yaw - a.yaw).abs() < 0.25_f32.to_radians()
            && (lx - x).hypot(lz - z) < 5.0 && (ly - y).abs() < 5.0
            && dx.hypot(dz) > 1.0
            && dx * (a.point.0[0] - lx) + dz * (a.point.0[2] - lz) > 0.0
        {
            a.last = origin;
            return Some((a.point, dx.atan2(dz)));
        }
    }
    *state = None;
    let point = virtual_point(origin, height, yaw)?;
    *state = Some(Anchor { owner, camera, yaw, point, last: origin });
    Some((point, yaw))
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
        let h = height(player);
        let (point, bearing) = fixed_target(
            &mut ANCHOR.lock().unwrap_or_else(|e| e.into_inner()), armed, camera, origin, h, yaw,
        )?;
        // Snap toward the same world point used by native aim.
        let before = if STEP_PENDING
            .compare_exchange(armed, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            let slot = physics.add(game::PHYSICS_ROTATION_OFFSET + 4).cast::<f32>();
            let previous = slot.read_unaligned();
            let facing = step_yaw(previous, bearing)?;
            slot.write_unaligned(facing);
            Some(wrap_pi(facing - previous))
        } else {
            None
        };
        Some((point, bearing, before))
    }
}

// 0x1407F0C76 and 0x1407F0CD3 share the first four arguments. The latter
// accepts a caller-owned float4 and a sixth argument enabling local aim even
// when ChrIns+1070 is zero (0x1407F183A). The point lives only for this call.
unsafe extern "system" fn detour(man: *mut u8, dt: f32, ctrl: *mut u8, pad: *mut u8) {
    let Some(original) = ORIGINAL.get() else { return };
    unsafe {
        let Some((point, bearing, before)) = target(ctrl) else {
            return original(man, dt, ctrl, pad);
        };
        let aim = std::mem::transmute::<usize, Aim>(AIM);
        aim(man, dt, ctrl, pad, &point, 1);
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
            let error = wrap_pi(read(0x44) - bearing - std::f32::consts::PI);
            log::info!(
                "MOVE_V7 virtual={n} aim_error={:.2} turn={:.1} move_angle={:.1} move=({:.2},{:.2}) anchor=({:.2},{:.2},{:.2}) bearing={:.1}",
                error.to_degrees(),
                read(0x24).to_degrees(),
                read(0x43c).to_degrees(),
                read(0x10),
                read(0x18), point.0[0], point.0[1], point.0[2], bearing.to_degrees()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};
    #[test]
    fn strafe_keeps_world_point_and_step_faces_it() {
        let mut state = None;
        let origin = Point([0., 0., 0., 1.]);
        let (point, _) = fixed_target(&mut state, 1, 2, origin, 1.6, 0.).unwrap();
        let moved = Point([3., 0.3, 0., 1.]);
        let (same, bearing) = fixed_target(&mut state, 1, 2, moved, 1.6, 0.001).unwrap();
        assert_eq!(same.0, point.0);
        assert!((bearing - (-3_f32).atan2(10.)).abs() < 1e-5);
        assert!(wrap_pi(step_yaw(0., bearing).unwrap() - bearing - PI).abs() < 1e-5);
        let (turned, _) = fixed_target(&mut state, 1, 2, moved, 1.6, FRAC_PI_2).unwrap();
        assert!((turned.0[0] - 13.).abs() < 1e-5);
    }

    #[test]
    fn replant_on_crossing_owner_camera_or_teleport() {
        for (owner, camera, z) in [(1,2,9.5), (1,2,11.5), (3,2,7.), (1,3,7.), (1,2,50.)] {
            let mut state = None;
            let at = |v| Point([0., 0., v, 1.]);
            for v in [0., 4., 8.] {
                assert_eq!(fixed_target(&mut state, 1, 2, at(v), 1., 0.).unwrap().0.0[2], 10.);
            }
            let (point, _) = fixed_target(&mut state, owner, camera, at(z), 1., 0.).unwrap();
            assert_eq!(point.0[2], z + 10.);
            assert!(fixed_target(&mut state, owner, camera, at(z), 1., f32::NAN).is_none());
            assert!(state.is_none());
        }
    }

    #[test]
    fn step_snap_uses_latest_bearing_even_across_wrap() {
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
