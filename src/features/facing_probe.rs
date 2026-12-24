//! Facing realign: the camera hook, the yaw writer, and read-only diagnostics.
//!
//! The research trail lives in `docs/朝向回正调研.md` and
//! `docs/转身动画接口调研.md`. Everything that only served an abandoned
//! experiment (manipulator move-vector injection, `BehaviorTurn` forced turn,
//! `SprjChrTimeActModule::RequestTimeAct`) has been removed; the conclusions are
//! kept in those documents.
//!
//! ## Why the camera needs a hook
//!
//! The realign target is "where the camera looks", and Sekiro keeps no stable
//! global pointer to the camera object. [`game::CAMERA_UPDATE`] receives it as
//! its first argument every tick, so the probe hooks that function and caches
//! the pointer. Everything else is read only.
//!
//! ## Markers
//!
//! | marker | effect |
//! |---|---|
//! | `facing_probe.enable` | log one `FACING` line every [`LOG_EVERY_TICKS`] ticks |
//! | `facing_hold.enable` | force the camera-forward facing every tick and report engine write-backs |
//! | `facing_dump.enable` | one-shot structural dump (module bag, ChrCtrl vtable) |
//! | `facing_anim.enable` | log the live animation id whenever it changes |
//! | `facing_off.enable` | leave the facing completely alone (observe vanilla behaviour) |

pub mod attack_turn;
pub mod movement;

use std::{
    ffi::c_void,
    mem,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering},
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
static LOG_ENABLED: AtomicBool = AtomicBool::new(false);
static HOLD_ENABLED: AtomicBool = AtomicBool::new(false);
static DUMP_PENDING: AtomicBool = AtomicBool::new(false);
static ANIM_LOG_ENABLED: AtomicBool = AtomicBool::new(false);
/// Combined key of the watched animation ids, so [`anim_log_line`] only emits a
/// line when something actually changed.
static ANIM_KEY: AtomicU64 = AtomicU64::new(u64::MAX);
static REALIGN_HOLD: AtomicU8 = AtomicU8::new(0);
static TICKS: AtomicU32 = AtomicU32::new(0);
static LAST_WRITTEN: AtomicU32 = AtomicU32::new(0);
static HOLD_TICKS: AtomicU32 = AtomicU32::new(0);
/// `facing_off.enable`: leave the facing alone so vanilla behaviour is visible.
static REALIGN_DISABLED: AtomicBool = AtomicBool::new(false);

/// 15 ticks ≈ 4 lines/second at 60 fps: fast enough to see the yaw move while
/// the player turns, slow enough that the log stays readable.
const LOG_EVERY_TICKS: u32 = 15;

/// Install the camera hook. `logging` only controls the calibration log; the
/// hook itself is what makes the facing realign possible, so it is always
/// installed (the prologue check still guards against unsupported builds).
pub fn install(logging: bool, hold: bool) -> Result<()> {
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
    LOG_ENABLED.store(logging, Ordering::Release);
    HOLD_ENABLED.store(hold, Ordering::Release);
    log::warn!(
        "facing: camera update hook installed (target={target:#x}, logging={logging}, hold={hold})"
    );
    Ok(())
}

/// True once the camera pointer has been captured: from then on the facing can
/// be written directly instead of synthesising a W press.
pub fn can_realign() -> bool {
    ENABLED.load(Ordering::Acquire) && CAMERA.load(Ordering::Acquire) != 0
}

/// Turn every facing write off, including the synthetic-W fallback
/// (`facing_off.enable`).
pub fn disable_realign(disabled: bool) {
    REALIGN_DISABLED.store(disabled, Ordering::Release);
    if disabled {
        log::warn!("facing: realign disabled by marker (mod will not touch the facing)");
    }
}

/// True when `facing_off.enable` is present, i.e. the mod must not realign.
pub fn realign_disabled() -> bool {
    REALIGN_DISABLED.load(Ordering::Acquire)
}

/// Ask for a one-shot structural dump (ChrCtrl candidate, module bag, physics)
/// on the next tick where the player exists. Enabled by `facing_dump.enable`.
pub fn request_dump() {
    DUMP_PENDING.store(true, Ordering::Release);
}

/// Log the live animation id so a vanilla turn can be identified.
pub fn enable_anim_log(enabled: bool) {
    ANIM_LOG_ENABLED.store(enabled, Ordering::Release);
}

/// Keep the forced facing alive for at least `ticks` more ticks, and write it
/// right away so the action's first frame is already aligned.
pub fn hold_for(ticks: u8) {
    let current = REALIGN_HOLD.load(Ordering::Acquire);
    if current < ticks {
        REALIGN_HOLD.store(ticks, Ordering::Release);
    }
    write_facing("hold");
}

/// Stop forcing the facing (used as soon as the player starts walking: forcing
/// the yaw during free movement redirects the movement itself).
pub fn cancel_hold() {
    REALIGN_HOLD.store(0, Ordering::Release);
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
    if REALIGN_HOLD.load(Ordering::Acquire) > 0 {
        realign_step();
    } else if HOLD_ENABLED.load(Ordering::Acquire) {
        hold_step();
    }
    if ANIM_LOG_ENABLED.load(Ordering::Acquire) {
        // Every tick: a tap-turn animation lasts a few dozen frames and must
        // not be aliased away by a coarse sampler.
        anim_log_line();
    }
    if DUMP_PENDING.load(Ordering::Acquire) {
        dump_once();
    }
    if !LOG_ENABLED.load(Ordering::Acquire) {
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

fn realign_step() {
    write_facing("tick");
    let current = REALIGN_HOLD.load(Ordering::Acquire);
    if current > 0 {
        REALIGN_HOLD.store(current - 1, Ordering::Release);
    }
}

/// Write "face where the camera looks" into the physics rotation.
///
/// Calibrated from a live run (see `docs/朝向回正调研.md`): while walking
/// forward the player's `rot[1]` settles at `cam_yaw + 180°` (walking backwards
/// it is `cam_yaw`), and the other three floats carry the animation/lean value,
/// so only `rot[1]` is touched.
fn write_facing(reason: &str) {
    let camera = CAMERA.load(Ordering::Acquire);
    let Some(player) = game::player_ins() else {
        return;
    };
    let Some(physics) = game::player_physics(player) else {
        return;
    };
    if camera == 0 {
        log::debug!("FACING_REALIGN skipped: camera pointer not captured yet");
        return;
    }

    let camera_yaw = unsafe { read_f32(camera + game::CAMERA_YAW_OFFSET) };
    if !camera_yaw.is_finite() {
        return;
    }
    let target = wrap_pi(camera_yaw + std::f32::consts::PI);
    let yaw_slot = physics as usize + game::PHYSICS_ROTATION_OFFSET + 4;
    let previous = unsafe { read_f32(yaw_slot) };
    unsafe { (yaw_slot as *mut f32).write_unaligned(target) };
    log::debug!(
        "FACING_REALIGN write {:.2}deg (was {:.2}deg) cam_yaw={:.2}deg reason={reason}",
        target.to_degrees(),
        previous.to_degrees(),
        camera_yaw.to_degrees(),
    );
}

/// One-shot structural dump used while mapping the ChrCtrl vtable.
fn dump_once() {
    let Some(player) = game::player_ins() else {
        return; // no player yet, keep the request pending
    };
    DUMP_PENDING.store(false, Ordering::Release);
    log::warn!("FACING_DUMP player={player:p}");

    let bag = unsafe { *(player.add(game::PLAYER_MODULE_REGISTRY_OFFSET) as *const usize) };
    log::warn!("FACING_DUMP bag={bag:#x}");
    if bag != 0 {
        for i in 0..20 {
            let slot = unsafe { *((bag as *const usize).add(i)) };
            log::warn!("FACING_DUMP bag[{i:#04x}]={slot:#x}");
        }
    }

    let obj = unsafe { *(player.add(game::CHR_CTRL_OFFSET) as *const usize) };
    log::warn!("FACING_DUMP chr+0x50={obj:#x}");
    if obj != 0 {
        let vtable = unsafe { *(obj as *const usize) };
        log::warn!("FACING_DUMP chr+0x50.vt={vtable:#x}");
        if vtable != 0 {
            for i in 0..34 {
                let entry = unsafe { *((vtable as *const usize).add(i)) };
                log::warn!("FACING_DUMP vt[{:#04x}]={entry:#x}", i * 8);
            }
        }
    }

    if let Some(physics) = game::player_physics(player) {
        let rotation = unsafe { read_f32x4(physics as usize + game::PHYSICS_ROTATION_OFFSET) };
        log::warn!("FACING_DUMP phys={physics:p} rot={rotation:?}");
    }
}

/// Log every change of the live animation id.
///
/// Four candidate slots are dumped together because which module holds the
/// current action is not confirmed for Sekiro, and a wrong guess would cost a
/// whole game restart. The line is emitted only when a watched id changes, so a
/// short turn animation cannot slip past a coarse sampler.
fn anim_log_line() {
    let Some(player) = game::player_ins() else {
        return;
    };
    let bag = unsafe { *(player.add(game::PLAYER_MODULE_REGISTRY_OFFSET) as *const usize) };
    if bag == 0 {
        return;
    }
    // (module slot, forward offset) candidates for "current animation id".
    const WATCH: [(usize, usize); 4] =
        [(0x10, 0x20), (0x10, 0x24), (0x18, 0x20), (0x28, 0x20)];
    let mut ids = [u32::MAX; 4];
    for (index, (slot, forward)) in WATCH.iter().enumerate() {
        if !crate::memory::is_valid_read_ptr(bag + slot, 8) {
            continue;
        }
        let module = unsafe { *((bag + slot) as *const usize) };
        if module == 0 || !crate::memory::is_valid_read_ptr(module + forward, 4) {
            continue;
        }
        ids[index] = unsafe { read_u32(module + forward) };
    }
    let mut key = 0u64;
    for id in ids {
        key = key.rotate_left(16) ^ u64::from(id);
    }
    if ANIM_KEY.swap(key, Ordering::AcqRel) == key {
        return;
    }
    let facing = game::player_physics(player)
        .map(|physics| unsafe { read_f32(physics as usize + game::PHYSICS_ROTATION_OFFSET + 4) })
        .unwrap_or(f32::NAN);
    log::warn!(
        "FACING_ANIM ids=[bag10+20={} bag10+24={} bag18+20={} bag28+20={}] facing={:.2}deg",
        ids[0],
        ids[1],
        ids[2],
        ids[3],
        facing.to_degrees(),
    );
}

unsafe fn read_u32(address: usize) -> u32 {
    unsafe { (address as *const u32).read_unaligned() }
}

/// Hold mode: force the camera-forward facing on every tick and report how much
/// the game rewrote the field between our two writes.
///
/// `engine` is `was - previous_target`: 0 means nobody else touched the value,
/// non-zero means the animation/turn system owns the field in the current state
/// and our write is only a suggestion. The log line is what decides whether a
/// state can be held at all.
fn hold_step() {
    let camera = CAMERA.load(Ordering::Acquire);
    let Some(player) = game::player_ins() else {
        return;
    };
    let Some(physics) = game::player_physics(player) else {
        return;
    };
    if camera == 0 {
        return;
    }

    let camera_yaw = unsafe { read_f32(camera + game::CAMERA_YAW_OFFSET) };
    let target = wrap_pi(camera_yaw + std::f32::consts::PI);
    let yaw_slot = physics as usize + game::PHYSICS_ROTATION_OFFSET + 4;
    let was = unsafe { read_f32(yaw_slot) };
    let previous_target = f32::from_bits(LAST_WRITTEN.load(Ordering::Acquire));
    let engine = wrap_pi(was - previous_target).to_degrees();
    unsafe { (yaw_slot as *mut f32).write_unaligned(target) };
    LAST_WRITTEN.store(target.to_bits(), Ordering::Release);

    let count = HOLD_TICKS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if count % LOG_EVERY_TICKS == 0 && count > 1 {
        log::debug!(
            "FACING_HOLD was={:.2}deg target={:.2}deg engine={engine:+.2}deg cam={:.2}deg",
            was.to_degrees(),
            target.to_degrees(),
            camera_yaw.to_degrees(),
        );
    }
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
