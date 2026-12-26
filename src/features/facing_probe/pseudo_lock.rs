//! Always-on pseudo lock-on.
//!
//! While the lock target manager reports no real target, the player is pointed
//! at a virtual target ten units ahead of the player along the camera's
//! forward direction, using the same three fields the native lock manager
//! writes: `ChrIns + 0x1070` (locked), `ChrIns + 0x1080` (lock point) and the
//! inverted `ChrCtrl + 0x2D1`. The engine's locked branches then handle facing,
//! movement direction and action aim by themselves; the camera itself is not
//! locked. A real lock-on always takes precedence and ends the fake lock while
//! it lasts.

use std::{
    ffi::c_void,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use anyhow::{Result, anyhow, ensure};

use super::{CAMERA, game, hook_util};

const LOCK_MANAGER_UPDATE: usize = 0x1409C5FE0;
const LOCK_MANAGER_UPDATE_PREFIX: [u8; 16] = [
    0x48, 0x8B, 0xC4, 0x55, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8D,
];
/// `LockTgtManImp + 0x2830`: the native "locked onto a real target" state.
const LOCK_MANAGER_STATE_OFFSET: usize = 0x2830;
pub(super) const PLAYER_LOCKED_OFFSET: usize = 0x1070;
const PLAYER_LOCK_POINT_OFFSET: usize = 0x1080;
/// `ChrCtrl + 0x2D1`: 1 keeps the unlocked movement branch, 0 allows the locked one.
const CHR_CTRL_LOCKED_OFFSET: usize = 0x2D1;
const TARGET_DISTANCE: f32 = 10.0;

/// Native `ChrIns` helpers the locked aim branch calls for its origin and
/// height; reusing them keeps the virtual point on the exact same baseline.
const POSITION: usize = 0x1407DCF20;
const HEIGHT: usize = 0x1409EFB70;
const POSITION_PREFIX: &[u8] = &[0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0x41, 0x10, 0x48, 0x8B, 0xDA];
const HEIGHT_PREFIX: &[u8] = &[0x48, 0x8B, 0x81, 0xF8, 0x1F, 0, 0, 0x48, 0x8B, 0x48, 0x68, 0xE9, 0xB0, 0xFB, 0x1C, 0];

#[repr(C, align(16))]
struct Point([f32; 4]);

type Position = unsafe extern "system" fn(*mut u8, *mut Point) -> *mut Point;
type Height = unsafe extern "system" fn(*mut u8) -> f32;
type Update = unsafe extern "system" fn(usize, f32, usize);

static ORIGINAL: OnceLock<Update> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(false);
static VIRTUAL_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn virtual_active() -> bool {
    ENABLED.load(Ordering::Acquire) && VIRTUAL_ACTIVE.load(Ordering::Acquire)
}

static APPLIED: AtomicU64 = AtomicU64::new(0);

pub fn install() -> Result<()> {
    ensure!(super::ENABLED.load(Ordering::Acquire), "相机钩子不可用");
    for (address, prefix) in [(POSITION, POSITION_PREFIX), (HEIGHT, HEIGHT_PREFIX)] {
        ensure!(
            crate::hook_target_ready(address, prefix),
            "伪锁定辅助函数不匹配 {address:#x}"
        );
    }
    ensure!(
        crate::hook_target_ready(LOCK_MANAGER_UPDATE, &LOCK_MANAGER_UPDATE_PREFIX),
        "锁目标管理器更新函数不匹配 {LOCK_MANAGER_UPDATE:#x}"
    );
    let trampoline = hook_util::create_hook_with_retry(
        LOCK_MANAGER_UPDATE as *mut c_void,
        update_detour as *mut c_void,
        "pseudo lock (lock target manager)",
        false,
    )?;
    ORIGINAL
        .set(unsafe { std::mem::transmute::<*mut c_void, Update>(trampoline) })
        .map_err(|_| anyhow!("伪锁定钩子重复安装"))?;
    Ok(())
}

/// Armed only while gameplay input is running and the switch is on.
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
    if !enabled {
        VIRTUAL_ACTIVE.store(false, Ordering::Release);
    }
}

fn state_locked(manager: usize) -> bool {
    manager != 0 && unsafe { ((manager + LOCK_MANAGER_STATE_OFFSET) as *const u8).read() != 0 }
}

unsafe extern "system" fn update_detour(manager: usize, dt: f32, arg: usize) {
    let Some(original) = ORIGINAL.get().copied() else { return };
    let active = ENABLED.load(Ordering::Acquire) && !super::realign_disabled();
    let real_before = state_locked(manager);
    if active && manager != 0 && !real_before {
        // Let the manager see an unlocked player; otherwise its own per-frame
        // lock handling would branch on our fake flag.
        if let Some(player) = game::player_ins() {
            unsafe { player.add(PLAYER_LOCKED_OFFSET).write(0) };
        }
    }
    unsafe { original(manager, dt, arg) };
    let applied = active && manager != 0 && !state_locked(manager)
        && game::player_ins().is_some_and(|player| unsafe { apply(player) });
    VIRTUAL_ACTIVE.store(applied, Ordering::Release);
}

/// Point the player's lock fields at the virtual target ahead of the camera.
unsafe fn apply(player: *mut u8) -> bool {
    let camera = CAMERA.load(Ordering::Acquire);
    if camera == 0 {
        return false;
    }
    let ctrl = unsafe { (player.add(game::CHR_CTRL_OFFSET) as *const usize).read() };
    if ctrl == 0 {
        return false;
    }
    let yaw = unsafe { super::read_f32(camera + game::CAMERA_YAW_OFFSET) };
    if !yaw.is_finite() {
        return false;
    }
    let mut origin = Point([0.; 4]);
    unsafe { std::mem::transmute::<usize, Position>(POSITION)(ctrl as *mut u8, &mut origin) };
    let height = unsafe { std::mem::transmute::<usize, Height>(HEIGHT)(player) };
    let Some(point) = virtual_point(origin, height, yaw) else { return false };

    unsafe {
        (player.add(PLAYER_LOCK_POINT_OFFSET) as *mut [f32; 4]).write_unaligned(point.0);
        player.add(PLAYER_LOCKED_OFFSET).write(1);
        let forced = module_forces_unlocked(player);
        (ctrl as *mut u8)
            .add(CHR_CTRL_LOCKED_OFFSET)
            .write(u8::from(forced));
    }
    let n = APPLIED.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if n < 4 || n % 600 == 0 {
        log::info!("PSEUDO_LOCK applied={n} yaw={:.2}deg", yaw.to_degrees());
    }
    true
}

/// Mirrors the bit the native lock-flag writer (`0x1409F6130`) also consults:
/// when set, `ChrCtrl + 0x2D1` stays 1 even while locked.
fn module_forces_unlocked(player: *mut u8) -> bool {
    let registry = unsafe { (player.add(game::PLAYER_MODULE_REGISTRY_OFFSET) as *const usize).read() };
    if registry == 0 {
        return false;
    }
    let first = unsafe { (registry as *const usize).read() };
    first != 0 && unsafe { ((first + 0x12) as *const u8).read() & 1 != 0 }
}

fn virtual_point(origin: Point, height: f32, camera: f32) -> Option<Point> {
    // Engine yaw = atan2(dx, dz) + PI. Camera yaw already includes this
    // half-turn relative to the body's forward, so use it without adding PI.
    let [x, y, z, w] = origin.0;
    let (dx, dz) = camera.sin_cos();
    let goal = Point([x + TARGET_DISTANCE * dx, y + height, z + TARGET_DISTANCE * dz, w]);
    goal.0.iter().all(|v| v.is_finite()).then_some(goal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::wrap_pi;
    use std::f32::consts::{FRAC_PI_2, PI};

    #[test]
    fn virtual_point_tracks_horizontal_camera_and_matches_native_yaw() {
        for yaw in [0., FRAC_PI_2, -FRAC_PI_2, PI, -PI, 0.8] {
            let point = virtual_point(Point([12., 3., -17., 1.]), 1.6, yaw).unwrap();
            let [x, y, z, w] = point.0;
            assert_eq!((y, w), (4.6, 1.));
            assert!(((x - 12.).hypot(z + 17.) - TARGET_DISTANCE).abs() < 1e-5);
            let native = (x - 12.).atan2(z + 17.) + PI;
            assert!(wrap_pi(native - (yaw + PI)).abs() < 1e-5);
        }
        assert!(virtual_point(Point([0.; 4]), 0., f32::NAN).is_none());
        assert!(virtual_point(Point([0.; 4]), f32::INFINITY, 0.).is_none());
    }
}
