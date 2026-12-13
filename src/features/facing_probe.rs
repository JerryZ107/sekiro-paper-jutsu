//! Facing-realign probe — diagnostic only, never writes game state.
//!
//! The research in `docs/朝向回正调研.md` needs two numbers that can only be
//! calibrated in a live game:
//!
//! * the player's facing yaw (`physics module + 0x70`, second float), and
//! * the camera yaw (`camera + 0x174`).
//!
//! Sekiro keeps no stable global pointer to the camera object, but
//! [`game::CAMERA_UPDATE`] receives it as its first argument every tick, so the
//! probe hooks that function and caches the pointer. Everything else is read
//! only — no writes to the camera or to the physics module.
//!
//! Enable it by dropping `facing_probe.enable` next to the DLL. The probe then
//! logs one `FACING` line every [`LOG_EVERY_TICKS`] ticks, which is enough to
//! walk around, turn the camera and read off the sign/offset of the yaw pair.

use std::{
    ffi::c_void,
    mem,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    },
};

use anyhow::{Result, anyhow};

use crate::{game, hook_util};

/// `0x14073C260` calls: `(camera, float, r8, r9)`. Only `camera` is used here;
/// the rest is forwarded untouched so the game sees the exact same call.
type CameraUpdateFn = unsafe extern "system" fn(usize, f32, usize, usize) -> usize;

static CAMERA_HOOK_ORIG: OnceLock<CameraUpdateFn> = OnceLock::new();
static CAMERA: AtomicUsize = AtomicUsize::new(0);
static ENABLED: AtomicBool = AtomicBool::new(false);
static TICKS: AtomicU32 = AtomicU32::new(0);

/// 15 ticks ≈ 4 lines/second at 60 fps: fast enough to see the yaw move while
/// the player turns, slow enough that the log stays readable.
const LOG_EVERY_TICKS: u32 = 15;

/// Install the camera hook. The caller decides whether the probe is wanted; this
/// function only refuses to patch a target whose prologue does not match the
/// supported build.
pub fn install() -> Result<()> {
    let target = game::CAMERA_UPDATE;
    if !crate::hook_target_ready(target, &game::CAMERA_UPDATE_PREFIX) {
        return Err(anyhow!(
            "camera update prologue mismatch at {target:#x} (unsupported Sekiro build?)"
        ));
    }

    let original = hook_util::create_hook_with_retry(
        target as *mut c_void,
        camera_detour as *mut c_void,
        "facing probe (camera update)",
        false,
    )?;
    let original: CameraUpdateFn = unsafe { mem::transmute(original) };
    CAMERA_HOOK_ORIG
        .set(original)
        .map_err(|_| anyhow!("facing probe hook was already installed"))?;

    ENABLED.store(true, Ordering::Release);
    log::warn!("facing_probe: camera update hook installed (target={target:#x})");
    Ok(())
}

unsafe extern "system" fn camera_detour(camera: usize, arg1: f32, arg2: usize, arg3: usize) -> usize {
    if camera != 0 {
        CAMERA.store(camera, Ordering::Release);
    }
    match CAMERA_HOOK_ORIG.get().copied() {
        Some(original) => unsafe { original(camera, arg1, arg2, arg3) },
        // The hook is enabled only after `CAMERA_HOOK_ORIG` is set, so this is
        // unreachable in practice; returning 0 keeps the game alive regardless.
        None => 0,
    }
}

/// Called once per game tick from the `process_input` detour.
pub fn tick() {
    if !ENABLED.load(Ordering::Acquire) {
        return;
    }
    let count = TICKS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if count % LOG_EVERY_TICKS != 0 {
        return;
    }

    let Some(player) = game::player_ins() else {
        return;
    };
    let Some(physics) = game::player_physics(player) else {
        return;
    };

    let rotation = unsafe { read_f32x4(physics as usize + game::PHYSICS_ROTATION_OFFSET) };
    let camera = CAMERA.load(Ordering::Acquire);
    if camera == 0 {
        log::warn!("FACING waiting for camera hook (rot={rotation:?})");
        return;
    }
    let camera_yaw = unsafe { read_f32(camera + game::CAMERA_YAW_OFFSET) };
    let camera_pitch = unsafe { read_f32(camera + game::CAMERA_PITCH_OFFSET) };

    let facing_yaw = rotation[1];
    let delta = wrap_pi(facing_yaw - camera_yaw).to_degrees();
    let delta_shifted = wrap_pi(facing_yaw - camera_yaw - std::f32::consts::PI).to_degrees();

    log::warn!(
        "FACING facing={:.2}deg cam_yaw={:.2}deg cam_pitch={:.2}deg d={delta:+.2}deg d-pi={delta_shifted:+.2}deg rot=[{:.4}, {:.4}, {:.4}, {:.4}]",
        facing_yaw.to_degrees(),
        camera_yaw.to_degrees(),
        camera_pitch.to_degrees(),
        rotation[0],
        rotation[1],
        rotation[2],
        rotation[3],
    );
}

/// Wrap an angle difference into `(-PI, PI]`.
fn wrap_pi(angle: f32) -> f32 {
    let two_pi = std::f32::consts::TAU;
    let mut wrapped = (angle + std::f32::consts::PI) % two_pi;
    if wrapped < 0.0 {
        wrapped += two_pi;
    }
    wrapped - std::f32::consts::PI
}

unsafe fn read_f32(address: usize) -> f32 {
    unsafe { (address as *const f32).read_unaligned() }
}

unsafe fn read_f32x4(address: usize) -> [f32; 4] {
    unsafe { [0, 1, 2, 3].map(|i| ((address + i * 4) as *const f32).read_unaligned()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_pi_maps_into_half_open_range() {
        assert!((wrap_pi(0.0) - 0.0).abs() < 1e-6);
        assert!((wrap_pi(std::f32::consts::PI * 1.5) + std::f32::consts::PI * 0.5).abs() < 1e-6);
        assert!((wrap_pi(-std::f32::consts::PI * 1.5) - std::f32::consts::PI * 0.5).abs() < 1e-6);
    }
}
