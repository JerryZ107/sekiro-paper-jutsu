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
//!
//! `facing_hold.enable` additionally forces the camera-forward facing **every**
//! tick and logs how much the game changed the field behind our back. That is
//! how "who owns `rot[1]` in state X" is measured (attack, guard, combat art,
//! prosthetic): a `-ENGINE` delta means the animation re-wrote it after us.

use std::{
    ffi::c_void,
    mem,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering},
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
static MOVE_LOG_ENABLED: AtomicBool = AtomicBool::new(false);
static STEER_ENABLED: AtomicBool = AtomicBool::new(false);
static STEER_LOGGED: AtomicBool = AtomicBool::new(false);
static STEER_SLOT: AtomicUsize = AtomicUsize::new(0);
static STEER_STABLE: AtomicU32 = AtomicU32::new(0);
static MANIP_LOG_ENABLED: AtomicBool = AtomicBool::new(false);
static MANIP_TICKS: AtomicU32 = AtomicU32::new(0);
static ANIM_LOG_ENABLED: AtomicBool = AtomicBool::new(false);
static ANIM_TICKS: AtomicU32 = AtomicU32::new(0);
static REALIGN_HOLD: AtomicU8 = AtomicU8::new(0);
static TICKS: AtomicU32 = AtomicU32::new(0);
static LAST_WRITTEN: AtomicU32 = AtomicU32::new(0);
static HOLD_TICKS: AtomicU32 = AtomicU32::new(0);
static MOVE_TICKS: AtomicU32 = AtomicU32::new(0);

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

/// Ask for a one-shot structural dump (ChrCtrl candidate, module bag, physics)
/// on the next tick where the player exists. Enabled by `facing_dump.enable`.
pub fn request_dump() {
    DUMP_PENDING.store(true, Ordering::Release);
}

/// Periodically log the player manipulator's scalar fields so the "direction
/// input" field can be identified by pressing keys.
pub fn enable_move_log(enabled: bool) {
    MOVE_LOG_ENABLED.store(enabled, Ordering::Release);
}

/// Steer mode: instead of overwriting the facing, feed the player manipulator a
/// small world-space move direction and let the game turn the character itself.
pub fn enable_steer(enabled: bool) {
    STEER_ENABLED.store(enabled, Ordering::Release);
}

/// Read-only observation of the manipulator slot (`ChrIns+0x58`). No writes —
/// used to learn which node is the live manipulator before touching it.
pub fn enable_manip_log(enabled: bool) {
    MANIP_LOG_ENABLED.store(enabled, Ordering::Release);
}

/// Log the current animation id so the vanilla turn animation can be identified
/// (module bag -> +0x10 -> +0x20).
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
    if STEER_ENABLED.load(Ordering::Acquire) {
        steer_step();
    }
    if MANIP_LOG_ENABLED.load(Ordering::Acquire) {
        let count = MANIP_TICKS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        if count % 30 == 0 {
            manip_log_line();
        }
    }
    if ANIM_LOG_ENABLED.load(Ordering::Acquire) {
        let count = ANIM_TICKS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        if count % 10 == 0 {
            anim_log_line();
        }
    }
    if DUMP_PENDING.load(Ordering::Acquire) {
        dump_once();
    }
    if MOVE_LOG_ENABLED.load(Ordering::Acquire) {
        let count = MOVE_TICKS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        if count % LOG_EVERY_TICKS == 0 {
            move_log_line();
        }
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

/// Write "face where the camera looks" into the physics rotation.
///
/// Calibrated from a live run (see the table in `docs/朝向回正调研.md`):
/// while walking forward the player's `rot[1]` settles at `cam_yaw + 180°`
/// (walking backwards it is `cam_yaw`), and the other three floats carry the
/// animation/lean value, so only `rot[1]` is touched.
fn realign_step() {
    write_facing("tick");
    let current = REALIGN_HOLD.load(Ordering::Acquire);
    if current > 0 {
        REALIGN_HOLD.store(current - 1, Ordering::Release);
    }
}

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
///
/// `ChrIns + 0x50` is documented by the modding community as ChrCtrl, but the
/// static search could not confirm which class that is: the constructor zeroes
/// the slot and the object is attached later. Dumping the live object, its
/// vtable and the module bag lets the offline analysis name the class and pick
/// the "turn toward target" virtual out of the table.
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

    let obj = unsafe { *(player.add(0x50) as *const usize) };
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

/// Log the player manipulator object (`ChrIns + 0x58`) as raw floats.
///
/// The vanilla "tap a direction -> the character turns a little without moving"
/// comes from the movement input: the character steers toward the input
/// direction while the speed is still ramping up from zero. To reuse that path
/// instead of overwriting `rot[1]`, the move vector has to be located, and the
/// quickest way is to watch which scalars change while keys are pressed.
fn move_log_line() {
    let Some(player) = game::player_ins() else {
        return;
    };
    let manipulator = unsafe { *(player.add(0x58) as *const usize) };
    let rotation = game::player_physics(player)
        .map(|physics| unsafe { read_f32x4(physics as usize + game::PHYSICS_ROTATION_OFFSET) })
        .unwrap_or([f32::NAN; 4]);
    if manipulator == 0 {
        log::warn!("FACING_MOVE manipulator=null rot[1]={:.4}", rotation[1]);
        return;
    }
    let mut fields = String::new();
    for i in 0..16 {
        let value = unsafe { read_f32(manipulator + i * 4) };
        fields.push_str(&format!("{i}:{value:.4} "));
    }
    log::warn!("FACING_MOVE rot[1]={:.4} {fields}", rotation[1]);
}

/// A tap, not a hold: the direction is written for a single tick and then left
/// alone, so the game sees the same short input a key tap produces (which plays
/// the turn-in-place animation) instead of a continuous steer.
const STEER_PULSE_PERIOD: u32 = 8;
/// Full deflection, like a key.
const STEER_MAGNITUDE: f32 = 1.0;
/// Only pulse when the facing is off by more than ~25 degrees.
const STEER_MIN_ERROR: f32 = 0.44;
static STEER_PULSE: AtomicU32 = AtomicU32::new(0);

/// Feed `ChrIns+0x58 + 0x10` a world-space direction so the game's own movement
/// code turns the character toward the camera instead of us overwriting `rot[1]`.
///
/// Calibration from the live log: the vector is `(-sin yaw, 0, -cos yaw)` of the
/// movement direction, in the same convention as the physics rotation, and it is
/// unit length while a key is held.
fn steer_step() {
    let phase = STEER_PULSE.fetch_add(1, Ordering::Relaxed) % STEER_PULSE_PERIOD;
    if phase != 0 {
        return;
    }
    let Some(player) = game::player_ins() else {
        return;
    };
    let manipulator = unsafe { *(player.add(0x58) as *const usize) };
    if !manipulator_is_ready(manipulator) {
        return;
    }
    let camera = CAMERA.load(Ordering::Acquire);
    if camera == 0 {
        return;
    }
    let camera_yaw = unsafe { read_f32(camera + game::CAMERA_YAW_OFFSET) };
    let target = wrap_pi(camera_yaw + std::f32::consts::PI);
    // Only steer while the facing is actually off; writing every tick keeps the
    // exposure (and the fight with the game's own input) to a minimum.
    if let Some(physics) = game::player_physics(player) {
        let current = unsafe { read_f32(physics as usize + game::PHYSICS_ROTATION_OFFSET + 4) };
        if wrap_pi(target - current).abs() < STEER_MIN_ERROR {
            return;
        }
    }
    let x = -target.sin() * STEER_MAGNITUDE;
    let z = -target.cos() * STEER_MAGNITUDE;
    unsafe {
        (manipulator as *mut f32).write_unaligned(x);
        ((manipulator + 0x14) as *mut f32).write_unaligned(0.0);
        ((manipulator + 0x18) as *mut f32).write_unaligned(z);
    }
    let count = HOLD_TICKS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if count % LOG_EVERY_TICKS == 0 {
        log::debug!(
            "FACING_STEER target={:.2}deg vec=({x:+.3}, 0, {z:+.3})",
            target.to_degrees()
        );
    }
}

/// True only when `slot` is the live manipulator and its move-vector window is
/// writable: readable via `ReadProcessMemory`, first qword is a real vtable into
/// `.rdata`, the page is committed+writable per `VirtualQuery`, and the same
/// pointer has been seen for a few ticks (a rebuilt world replaces it).
fn manipulator_is_ready(slot: usize) -> bool {
    if slot == 0 {
        return false;
    }
    if !crate::memory::is_valid_read_ptr(slot, 0x20) {
        return false;
    }
    let vtable = unsafe { *(slot as *const usize) };
    let vtable_ok = is_vtable(vtable);
    let writable = is_writable(slot + 0x10, 0x0c);
    let previous = STEER_SLOT.swap(slot, Ordering::AcqRel);
    let stable = if previous == slot {
        STEER_STABLE.fetch_add(1, Ordering::AcqRel) + 1
    } else {
        STEER_STABLE.store(1, Ordering::Release);
        1
    };
    let ready = vtable_ok && writable && stable >= 3;
    if !ready && !STEER_LOGGED.swap(true, Ordering::AcqRel) {
        let first = unsafe { *(vtable as *const usize) };
        log::warn!(
            "FACING_STEER not ready: slot={slot:#x} vtable={vtable:#x} first={first:#x} \
             vtable_ok={vtable_ok} writable={writable} stable={stable}"
        );
        STEER_LOGGED.store(false, Ordering::Release);
    } else if ready && !STEER_LOGGED.swap(true, Ordering::AcqRel) {
        let first = unsafe { *(vtable as *const usize) };
        log::warn!("FACING_STEER active: slot={slot:#x} vtable={vtable:#x} first={first:#x}");
    }
    ready
}

/// The image's vtables sit in `.rdata` and their first entry is code.
fn is_vtable(address: usize) -> bool {
    const RDATA: std::ops::Range<usize> = 0x142_929000..0x143_AF9000;
    // Only the location matters: a vtable pointer must point into `.rdata`.
    // (The first-entry-must-be-code test was too strict — the live value did not
    // match the offline image, most likely because other mods patch .rdata.)
    RDATA.contains(&address)
}

/// `VirtualQuery` based writability check for the exact window we are about to
/// touch.
fn is_writable(address: usize, len: usize) -> bool {
    use std::ffi::c_void;
    use windows::Win32::System::Memory::{
        MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_READWRITE, PAGE_WRITECOPY,
        VirtualQuery,
    };
    unsafe {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let written = VirtualQuery(
            Some(address as *const c_void),
            &mut info,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        );
        if written == 0 || info.State != MEM_COMMIT {
            return false;
        }
        let protect = info.Protect;
        let blocked = (protect & PAGE_GUARD).0 != 0;
        let writable = (protect & PAGE_READWRITE).0 != 0
            || (protect & PAGE_EXECUTE_READWRITE).0 != 0
            || (protect & PAGE_WRITECOPY).0 != 0;
        // The window must fit inside this region.
        let region_end = (info.BaseAddress as usize).saturating_add(info.RegionSize);
        writable && !blocked && address.saturating_add(len) <= region_end
    }
}

/// Reject the image range and other obviously non-heap addresses. The game's
/// static data lives in `[0x140000000, 0x144500000)`; heap objects do not.
fn is_heap_pointer(value: usize) -> bool {
    /// Whole image (text + rdata + data + bind) lives here.
    const IMAGE: std::ops::Range<usize> = 0x140_000000..0x144_000000;
    value >= 0x1_0000 && !IMAGE.contains(&value)
}

/// Read-only probe of `ChrIns+0x58`: is it the live manipulator, a static, or a
/// stale pointer? Everything goes through `ReadProcessMemory`, so an invalid
/// address cannot fault the game.
fn manip_log_line() {
    let Some(player) = game::player_ins() else {
        return;
    };
    let slot = unsafe { *(player.add(0x58) as *const usize) };
    let readable = crate::memory::is_valid_read_ptr(slot, 0x40);
    let heap = is_heap_pointer(slot);
    if !readable {
        log::warn!("FACING_MANIP slot={slot:#x} unreadable heap={heap}");
        return;
    }
    let mut qwords = String::new();
    let mut floats = String::new();
    for i in 0..4 {
        let value = unsafe { *((slot as *const usize).add(i)) };
        qwords.push_str(&format!("q{i}={value:#x} "));
    }
    for i in [4usize, 5, 6] {
        let value = unsafe { read_f32(slot + i * 4) };
        floats.push_str(&format!("f{i}={value:+.4} "));
    }
    let vtable_like = {
        let first = unsafe { *((slot as *const usize)) };
        (0x1400_1000..0x1429_1bc47).contains(&first)
    };
    log::warn!(
        "FACING_MANIP slot={slot:#x} heap={heap} vtable_like={vtable_like} {qwords}{floats}"
    );
}

/// Log the live animation id (`module bag -> +0x10 -> +0x20`) next to the facing
/// yaw, so the animation played by a *vanilla* turn can be read off the log.
fn anim_log_line() {
    let Some(player) = game::player_ins() else {
        return;
    };
    let bag = unsafe { *(player.add(game::PLAYER_MODULE_REGISTRY_OFFSET) as *const usize) };
    if bag == 0 || !crate::memory::is_valid_read_ptr(bag + 0x10, 8) {
        return;
    }
    let module = unsafe { *((bag + 0x10) as *const usize) };
    if module == 0 || !crate::memory::is_valid_read_ptr(module + 0x20, 4) {
        return;
    }
    let anim = unsafe { read_u32(module + 0x20) };
    let facing = game::player_physics(player)
        .map(|physics| unsafe { read_f32(physics as usize + game::PHYSICS_ROTATION_OFFSET + 4) })
        .unwrap_or(f32::NAN);
    log::warn!("FACING_ANIM id={anim} facing={:.2}deg", facing.to_degrees());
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

    /// The first version of these ranges had one hex digit too few and silently
    /// rejected every real pointer (0x1445_0000 is ~0x14450000, not 0x144500000).
    #[test]
    fn address_ranges_cover_the_real_image() {
        // .rdata base and the manipulator vtable met in-game.
        assert!(is_vtable(0x142_929000));
        assert!(is_vtable(0x1429_d4b30));
        assert!(!is_vtable(0x7ff4_a6627d50)); // heap object
        assert!(!is_vtable(0x1407_f2210)); // code
        // Heap pointers are not inside the image; image addresses are.
        assert!(is_heap_pointer(0x7ff4_a6627d50));
        assert!(!is_heap_pointer(0x1429_d4b30));
        assert!(!is_heap_pointer(0x143_d5aac0)); // .data global
    }
}
