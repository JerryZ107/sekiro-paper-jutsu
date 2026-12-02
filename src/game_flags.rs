use std::{
    borrow::Cow,
    sync::{
        Mutex, Once, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use from_singleton::{FromSingleton, address_of};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use crate::menu_probe;

pub const PAPER_GUARD_FLAG: u32 = 1_000_701;
pub const FLOW_FLAG: u32 = 1_000_702;
pub const PRETURN_FLAG: u32 = 1_000_703;

// RVA from fromsoftware-rs for Sekiro 1.6.0.0 (Steam).
const FIELD_AREA_PTR_RVA: usize = 0x3d5c0a0;

// SprjEventFlagMan / FD4VirtualMemoryFlag layout (fromsoftware-rs sizes).
const CURRENT_WORLD_OFFSET: usize = 0x218;
const IS_INITIALIZED_OFFSET: usize = 0x228;
const EVENT_REGION_COUNT: usize = 10;
const EVENT_REGION_STRIDE: usize = 0x18;
const EVENT_BLOCK_STRIDE: usize = 0xa8;
const EVENT_ZONE_STRIDE: usize = 0x10;
const EVENT_ZONE_WORD_COUNT: usize = 32;

// FieldArea -> WorldRes / WorldInfo layout.
const FIELD_AREA_WORLD_RES_OFFSET: usize = 0x10;
const WORLD_AREA_INFO_LEN_OFFSET: usize = 0x08;
const WORLD_AREA_INFO_PTR_OFFSET: usize = 0x10;
const WORLD_AREA_INFO_STRIDE: usize = 0x38;
const WORLD_AREA_NUMBER_OFFSET: usize = 0x0b;
const WORLD_AREA_BLOCK_LEN_OFFSET: usize = 0x20;
const WORLD_AREA_BLOCK_PTR_OFFSET: usize = 0x28;
const WORLD_BLOCK_INFO_LEN_OFFSET: usize = 0x18;
const WORLD_BLOCK_INFO_PTR_OFFSET: usize = 0x20;
const WORLD_BLOCK_INFO_STRIDE: usize = 0xb0;
const WORLD_BLOCK_ID_OFFSET: usize = 0x08;
const WORLD_BLOCK_INDEX_OFFSET: usize = 0x20;

// Generous caps: the live world carries every loaded area's blocks.
const MAX_EVENT_BLOCKS: usize = 4096;
const MAX_AREA_INFOS: usize = 64;
const MAX_BLOCKS_PER_AREA: usize = 1024;

struct SprjEventFlagMan;

impl FromSingleton for SprjEventFlagMan {
    fn name() -> Cow<'static, str> {
        Cow::Borrowed("SprjEventFlagMan")
    }
}

static EVENT_FLAG_MANAGER: AtomicUsize = AtomicUsize::new(0);
static MONITOR_STARTED: Once = Once::new();

/// Block index is resolved once and kept forever, matching the version that
/// was verified working in-game (16:19). These flags live in a world-local
/// segment; re-resolving per world would follow each new world's zeroed bits
/// and flip the switches back to "on" after every map change.
static MENU_BLOCK_INDEX: OnceLock<u32> = OnceLock::new();
static LAST_FAILURE: Mutex<Option<&'static str>> = Mutex::new(None);
static TRACED_WORLD: Mutex<Option<usize>> = Mutex::new(None);
/// Last observed (world, flag word) pair, so every bit change and world switch
/// is visible in the log and can be told apart.
static LAST_WORD: Mutex<Option<(usize, u32)>> = Mutex::new(None);
/// Tracks the (world, flag-word) segment the canonical state was last
/// reconciled against. The pair identifies one world-local segment; any change
/// to either half means a new world loaded and its bits must be treated as a
/// blank slate, not as a player toggle.
static RECONCILED_SEGMENT: Mutex<Option<(usize, usize)>> = Mutex::new(None);
/// Serialises read-compare-writeback on the flag word so the monitor thread
/// and the game thread cannot misread each other's writes as player toggles.
static RECONCILE_LOCK: Mutex<()> = Mutex::new(());

/// Cross-world canonical state for the three menu switches. World-local flag
/// segments start zeroed on every world load, which silently "un-closes"
/// features the player turned off in the bonfire submenu; this copy is the
/// single source of truth while the game runs, and the live bits are
/// reconciled against it on every probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CanonicalSwitches {
    paper_guard: bool,
    flow: bool,
    preturn: bool,
}

static CANONICAL: Mutex<CanonicalSwitches> = Mutex::new(CanonicalSwitches {
    paper_guard: true,
    flow: true,
    preturn: true,
});
/// Set when a restore write to the world-local segment failed. While it is
/// set, a same-world bit mismatch must not be adopted as a player toggle,
/// because the mismatch is our own write not landing.
static PENDING_RESTORE: AtomicBool = AtomicBool::new(false);

/// Seeds the canonical switch state from cfg-derived defaults before the
/// monitor starts, so the first probe on a fresh (zeroed) world pushes the
/// player's cfg choices into the live bits instead of adopting the zeros.
pub fn seed_defaults(switches: MenuSwitches) {
    let mut canonical = CANONICAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *canonical = CanonicalSwitches {
        paper_guard: switches.paper_guard,
        flow: switches.flow,
        preturn: switches.preturn,
    };
    log::warn!(
        "menu flags: canonical seeded from cfg paper_guard={} flow={} preturn={}",
        canonical.paper_guard,
        canonical.flow,
        canonical.preturn
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FlagLocation {
    region: usize,
    area: u8,
    group: u8,
    zone: usize,
    word: usize,
    bit: u8,
}

impl FlagLocation {
    fn from_flag(flag: u32) -> Option<Self> {
        if flag > 99_999_999 {
            return None;
        }
        let area = ((flag / 100_000) % 100) as u8;
        if area >= 90 {
            return None;
        }
        Some(Self {
            region: ((flag / 10_000_000) % 10) as usize,
            area,
            group: ((flag / 10_000) % 10) as u8,
            zone: ((flag / 1_000) % 10) as usize,
            word: ((flag % 1_000) / 32) as usize,
            bit: 31 - ((flag % 1_000) % 32) as u8,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuSwitches {
    pub paper_guard: bool,
    pub flow: bool,
    pub preturn: bool,
}

/// Background probe that reports every transition of the bridge state, so a
/// silently unavailable bridge is visible in the log without opening a menu.
pub fn start_monitor() {
    MONITOR_STARTED.call_once(|| {
        let result = thread::Builder::new()
            .name("paper-jutsu-menu-flags".into())
            .spawn(|| {
                for _ in 0..600 {
                    match probe() {
                        Ok(switches) => log::debug!(
                            "menu flags: paper_guard={} flow={} preturn={}",
                            switches.paper_guard,
                            switches.flow,
                            switches.preturn
                        ),
                        Err(reason) => log::debug!("menu flags: pending ({reason})"),
                    }
                    thread::sleep(Duration::from_millis(500));
                }
            });
        if let Err(error) = result {
            log::warn!("menu flags probe could not start: {error}");
        }
    });
}

/// Reads the three bits together; the event script stores "enabled" as a clear
/// bit. `None` means the bridge is not ready and callers keep their cfg value.
pub fn menu_switches() -> Option<MenuSwitches> {
    match probe() {
        Ok(switches) => {
            note_failure(None);
            Some(switches)
        }
        Err(reason) => {
            note_failure(Some(reason));
            None
        }
    }
}

fn probe() -> Result<MenuSwitches, &'static str> {
    let paper = FlagLocation::from_flag(PAPER_GUARD_FLAG).ok_or("flag-id-invalid")?;
    let flow = FlagLocation::from_flag(FLOW_FLAG).ok_or("flag-id-invalid")?;
    let preturn = FlagLocation::from_flag(PRETURN_FLAG).ok_or("flag-id-invalid")?;
    if paper.area != flow.area
        || paper.area != preturn.area
        || paper.group != flow.group
        || paper.zone != flow.zone
        || paper.word != flow.word
    {
        return Err("flag-layout-mismatch");
    }

    let manager = event_flag_manager().ok_or("manager-unavailable")?;
    if read_u8(manager + IS_INITIALIZED_OFFSET).ok_or("initialized-unreadable")? == 0 {
        return Err("manager-not-initialized");
    }

    let world = read_usize(manager + CURRENT_WORLD_OFFSET).filter(|value| *value != 0).ok_or("world-unavailable")?;
    if paper.region >= EVENT_REGION_COUNT {
        return Err("region-out-of-range");
    }

    let region_stride = paper.region.checked_mul(EVENT_REGION_STRIDE).ok_or("region-mul")?;
    let region = world.checked_add(region_stride).ok_or("region-add")?;
    let blocks = read_usize(region).filter(|value| *value != 0).ok_or("region-blocks-null")?;
    let block_count = read_u32(region + 0x08).ok_or("region-count-unreadable")? as usize;
    if block_count == 0 || block_count > MAX_EVENT_BLOCKS {
        return Err("region-count-invalid");
    }

    let block_index = resolve_block_index(world, paper.area, paper.group)? as usize;
    if block_index >= block_count {
        return Err("block-index-out-of-range");
    }

    let block_off = block_index.checked_mul(EVENT_BLOCK_STRIDE).ok_or("block-mul")?;
    let block = blocks.checked_add(block_off).ok_or("block-add")?;
    let zone_off = paper.zone.checked_mul(EVENT_ZONE_STRIDE).ok_or("zone-mul")?;
    let zone = block.checked_add(zone_off).ok_or("zone-add")?;
    let words = read_usize(zone).filter(|value| *value != 0).ok_or("zone-words-null")?;
    if !menu_probe::range_readable(words, EVENT_ZONE_WORD_COUNT * std::mem::size_of::<u32>()) {
        return Err("zone-words-unreadable");
    }

    let word_off = paper.word.checked_mul(4).ok_or("word-mul")?;
    let word_addr = words.checked_add(word_off).ok_or("word-add")?;
    let word = read_u32(word_addr).ok_or("word-unreadable")?;

    let switches = reconcile(world, word_addr, word, paper, flow, preturn);
    Ok(switches)
}

#[inline]
fn bit_enabled(word: u32, bit: u8) -> bool {
    // The event script stores "enabled" as a clear bit: SetEventFlag(On) means
    // the feature is closed.
    word & (1u32 << bit) == 0
}

/// Replaces the old "read live bits and pray" path: world-local flag segments
/// start zeroed on every world load, so bits alone cannot be trusted across a
/// map change. The canonical copy survives the whole process. A segment is
/// identified by (world, word address): while the identity is unchanged, any
/// bit movement is a real player toggle and gets adopted; when the identity
/// changes (new world, or the same world pointer re-allocated at a different
/// address), the fresh segment's bits are blank and the canonical state is
/// written back so the submenu and the features agree again.
fn reconcile(
    world: usize,
    word_addr: usize,
    stale_word: u32,
    paper: FlagLocation,
    flow: FlagLocation,
    preturn: FlagLocation,
) -> MenuSwitches {
    let mask = (1u32 << paper.bit) | (1u32 << flow.bit) | (1u32 << preturn.bit);
    let _guard = RECONCILE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    // Re-read inside the lock: another thread may have written the word back
    // while we waited, and acting on the pre-lock value could misread that
    // restore as a player toggle.
    let word = read_u32(word_addr).unwrap_or(stale_word);
    let live = MenuSwitches {
        paper_guard: bit_enabled(word, paper.bit),
        flow: bit_enabled(word, flow.bit),
        preturn: bit_enabled(word, preturn.bit),
    };

    let segment = (world, word_addr);
    let previous_segment = {
        let mut tracked = RECONCILED_SEGMENT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let previous = *tracked;
        *tracked = Some(segment);
        previous
    };
    let mut canonical = CANONICAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    if previous_segment == Some(segment)
        && canonical.paper_guard == live.paper_guard
        && canonical.flow == live.flow
        && canonical.preturn == live.preturn
    {
        // Same segment, bits match canonical: steady state.
        PENDING_RESTORE.store(false, Ordering::Release);
        note_word(world, word);
        return live;
    }

    let restored = compose_word(word, mask, &canonical, paper.bit, flow.bit, preturn.bit);

    if previous_segment == Some(segment) && !PENDING_RESTORE.load(Ordering::Acquire) {
        // Same segment, bits moved: a genuine player toggle in the bonfire
        // submenu (all three entries live in one word, and a click moves
        // exactly one bit; the mismatch against canonical proves the player
        // asked for a change, in whichever direction).
        log::warn!(
            "menu flags: adopting submenu toggle paper_guard={} flow={} preturn={} (world {:#x})",
            live.paper_guard,
            live.flow,
            live.preturn,
            world
        );
        *canonical = CanonicalSwitches { paper_guard: live.paper_guard, flow: live.flow, preturn: live.preturn };
        note_word(world, word);
        return live;
    }

    // New segment (world reload or re-allocated flag memory) or a retry after
    // a failed write: the fresh world-local segment starts zeroed, which the
    // script reads as "all enabled". Push the canonical bits back (set =
    // feature closed, clear = feature enabled).
    log::warn!(
        "menu flags: segment change {:?} -> ({:#x}, {:#x}), restoring switches paper_guard={} flow={} preturn={} (word {:#010x}->{:#010x})",
        previous_segment.map(|(w, a)| format!("({w:#x}, {a:#x})")),
        world,
        word_addr,
        canonical.paper_guard,
        canonical.flow,
        canonical.preturn,
        word,
        restored
    );
    if restored != word {
        if write_u32(word_addr, restored) {
            PENDING_RESTORE.store(false, Ordering::Release);
        } else {
            PENDING_RESTORE.store(true, Ordering::Release);
            log::warn!("menu flags: writeback failed, flag word page not writable (will retry)");
        }
    } else {
        PENDING_RESTORE.store(false, Ordering::Release);
    }
    note_word(world, restored);
    MenuSwitches { paper_guard: canonical.paper_guard, flow: canonical.flow, preturn: canonical.preturn }
}

fn compose_word(word: u32, mask: u32, switches: &CanonicalSwitches, paper_bit: u8, flow_bit: u8, preturn_bit: u8) -> u32 {
    let mut out = word & !mask;
    if !switches.paper_guard {
        out |= 1u32 << paper_bit;
    }
    if !switches.flow {
        out |= 1u32 << flow_bit;
    }
    if !switches.preturn {
        out |= 1u32 << preturn_bit;
    }
    out
}

/// Keeps the "every bit change is visible" log, now keyed on (world, word) so a
/// world switch and a player toggle produce distinct lines.
fn note_word(world: usize, word: u32) {
    let mut last = LAST_WORD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *last != Some((world, word)) {
        log::warn!("menu flags: world={world:#x} word[21]={word:#010x}");
        *last = Some((world, word));
    }
}

/// Reports the bridge state only when it changes, to avoid log spam from the
/// per-frame sync path.
fn note_failure(reason: Option<&'static str>) {
    let mut guard = LAST_FAILURE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *guard == reason {
        return;
    }
    match reason {
        None => log::warn!("menu switches: event flag bridge active"),
        Some(reason) => log::warn!("menu switches: event flag bridge unavailable ({reason})"),
    }
    *guard = reason;
}

fn event_flag_manager() -> Option<usize> {
    let cached = EVENT_FLAG_MANAGER.load(Ordering::Acquire);
    if cached != 0 {
        return Some(cached);
    }
    let pointer = address_of::<SprjEventFlagMan>()?;
    let manager = pointer.as_ptr() as usize;
    if !menu_probe::range_readable(manager, 0x2b0) {
        return None;
    }
    EVENT_FLAG_MANAGER.store(manager, Ordering::Release);
    log::warn!("menu flags: SprjEventFlagMan={manager:#x}");
    Some(manager)
}

/// Resolves the region block index for (area, group) once and pins it, exactly
/// like the configuration verified working in-game. Re-resolving on world
/// change (my earlier per-world cache) made the bridge transiently unavailable
/// across map loads, and the fallback then reset switches to the cfg default.
fn resolve_block_index(world: usize, area: u8, group: u8) -> Result<u32, &'static str> {
    if let Some(index) = MENU_BLOCK_INDEX.get() {
        return Ok(*index);
    }
    match world_block_index(area, group) {
        Some(index) => {
            let _ = MENU_BLOCK_INDEX.set(index);
            log::warn!("menu flags: area={area} group={group} -> block={index} (pinned)");
            Ok(index)
        }
        None => {
            trace_block_table(world, area, group);
            Err("block-index-unresolved")
        }
    }
}

fn world_block_index(area: u8, group: u8) -> Option<u32> {
    let world_res = world_res()?;

    // Preferred path: the area's own block slice, matching the reference.
    if let Some(index) = lookup_in_area_blocks(world_res, area, group) {
        return Some(index);
    }
    // Fallback: the flat WorldInfo block list, in case the per-area sublist is
    // not populated for the global flag area.
    lookup_in_world_blocks(world_res, area, group)
}

fn lookup_in_area_blocks(world_res: usize, area: u8, group: u8) -> Option<u32> {
    let area_count = read_u32(world_res.checked_add(WORLD_AREA_INFO_LEN_OFFSET)?)? as usize;
    let area_infos = read_usize(world_res.checked_add(WORLD_AREA_INFO_PTR_OFFSET)?)?;
    if area_infos == 0 || area_count == 0 || area_count > MAX_AREA_INFOS {
        return None;
    }

    for area_index in 0..area_count {
        let info = area_infos.checked_add(area_index.checked_mul(WORLD_AREA_INFO_STRIDE)?)?;
        if read_u8(info.checked_add(WORLD_AREA_NUMBER_OFFSET)?)? != area {
            continue;
        }
        let block_count = read_u32(info.checked_add(WORLD_AREA_BLOCK_LEN_OFFSET)?)? as usize;
        let blocks = read_usize(info.checked_add(WORLD_AREA_BLOCK_PTR_OFFSET)?)?;
        if blocks == 0 || block_count == 0 || block_count > MAX_BLOCKS_PER_AREA {
            return None;
        }
        return scan_blocks(blocks, block_count, area, group);
    }
    None
}

fn lookup_in_world_blocks(world_res: usize, area: u8, group: u8) -> Option<u32> {
    let block_count = read_u32(world_res.checked_add(WORLD_BLOCK_INFO_LEN_OFFSET)?)? as usize;
    let blocks = read_usize(world_res.checked_add(WORLD_BLOCK_INFO_PTR_OFFSET)?)?;
    if blocks == 0 || block_count == 0 || block_count > MAX_EVENT_BLOCKS {
        return None;
    }
    scan_blocks(blocks, block_count, area, group)
}

fn scan_blocks(blocks: usize, block_count: usize, area: u8, group: u8) -> Option<u32> {
    for index in 0..block_count {
        let block = blocks.checked_add(index.checked_mul(WORLD_BLOCK_INFO_STRIDE)?)?;
        let id = read_u32(block.checked_add(WORLD_BLOCK_ID_OFFSET)?)?;
        let block_area = ((id >> 24) & 0xff) as u8;
        let block_group = ((id >> 16) & 0xff) as u8;
        if block_area == area && block_group == group {
            // Sekiro indexes the live EventWorld blocks by world_block_index
            // directly. An earlier "+1" (copied from the reference's bnd-file
            // ordering) was verified wrong in-game: without it, the 纸人替伤 and
            // 心流 switches toggle correctly; with it, lookups miss entirely.
            return read_u32(block.checked_add(WORLD_BLOCK_INDEX_OFFSET)?);
        }
    }
    None
}

fn world_res() -> Option<usize> {
    let base = game_base()?;
    let field_area = read_usize(base.checked_add(FIELD_AREA_PTR_RVA)?)?;
    if field_area == 0 {
        return None;
    }
    read_usize(field_area.checked_add(FIELD_AREA_WORLD_RES_OFFSET)?)
}

/// One-time dump of the block tables, so a failed lookup can be diagnosed from
/// the log instead of guesswork.
fn trace_block_table(world: usize, area: u8, group: u8) {
    let mut traced = TRACED_WORLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *traced == Some(world) {
        return;
    }
    *traced = Some(world);
    drop(traced);

    let Some(world_res) = world_res() else {
        log::warn!("menu flags: trace skipped, FieldArea/WorldRes null");
        return;
    };

    let area_count = read_u32(world_res.wrapping_add(WORLD_AREA_INFO_LEN_OFFSET)).unwrap_or(0);
    let area_infos = read_usize(world_res.wrapping_add(WORLD_AREA_INFO_PTR_OFFSET)).unwrap_or(0);
    let mut numbers = Vec::new();
    if area_infos != 0 {
        for index in 0..area_count.min(MAX_AREA_INFOS as u32) {
            let Some(stride) = (index as usize).checked_mul(WORLD_AREA_INFO_STRIDE) else { continue };
            let info = match area_infos.checked_add(stride) {
                Some(value) => value,
                None => continue,
            };
            let number = read_u8(info.wrapping_add(WORLD_AREA_NUMBER_OFFSET)).unwrap_or(0);
            numbers.push(number.to_string());
        }
    }

    let flat_count = read_u32(world_res.wrapping_add(WORLD_BLOCK_INFO_LEN_OFFSET)).unwrap_or(0);
    let flat = read_usize(world_res.wrapping_add(WORLD_BLOCK_INFO_PTR_OFFSET)).unwrap_or(0);
    let mut ids = Vec::new();
    if flat != 0 {
        for index in 0..flat_count.min(16) {
            let Some(stride) = (index as usize).checked_mul(WORLD_BLOCK_INFO_STRIDE) else { continue };
            let block = match flat.checked_add(stride) {
                Some(value) => value,
                None => continue,
            };
            let id = read_u32(block.wrapping_add(WORLD_BLOCK_ID_OFFSET)).unwrap_or(0);
            ids.push(format!("{id:#010x}"));
        }
    }

    log::warn!(
        "menu flags: trace want area={area} group={group} | world_res={world_res:#x} \
         area_count={area_count} areas=[{}] | flat_blocks={flat_count} ids=[{}]",
        numbers.join(","),
        ids.join(",")
    );
}

fn game_base() -> Option<usize> {
    static BASE: OnceLock<usize> = OnceLock::new();
    let base = *BASE.get_or_init(|| unsafe { GetModuleHandleW(None).map(|module| module.0 as usize).unwrap_or(0) });
    (base != 0).then_some(base)
}

fn read_u8(address: usize) -> Option<u8> {
    if !menu_probe::range_readable(address, 1) {
        return None;
    }
    Some(unsafe { (address as *const u8).read_unaligned() })
}

fn read_u32(address: usize) -> Option<u32> {
    if !menu_probe::range_readable(address, 4) {
        return None;
    }
    Some(unsafe { (address as *const u32).read_unaligned() })
}

fn read_usize(address: usize) -> Option<usize> {
    if address == 0 || !menu_probe::range_readable(address, std::mem::size_of::<usize>()) {
        return None;
    }
    Some(unsafe { (address as *const usize).read_unaligned() })
}

/// Writes one flag word back into the world-local segment. Uses
/// WriteProcessMemory so a read-only or paged-out region fails safely instead
/// of crashing the game; returns false in that case.
fn write_u32(address: usize, value: u32) -> bool {
    if address == 0 {
        return false;
    }
    use windows::Win32::System::{Diagnostics::Debug::WriteProcessMemory, Threading::GetCurrentProcess};
    unsafe {
        let mut written = 0usize;
        WriteProcessMemory(
            GetCurrentProcess(),
            address as *mut std::ffi::c_void,
            std::ptr::from_ref(&value).cast::<std::ffi::c_void>(),
            std::mem::size_of::<u32>(),
            Some(&mut written),
        )
        .is_ok()
            && written == std::mem::size_of::<u32>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_flags_map_to_area_10_group_0_zone_0() {
        assert_eq!(
            FlagLocation::from_flag(PAPER_GUARD_FLAG),
            Some(FlagLocation {
                region: 0,
                area: 10,
                group: 0,
                zone: 0,
                word: 21,
                bit: 2,
            })
        );
        assert_eq!(
            FlagLocation::from_flag(FLOW_FLAG),
            Some(FlagLocation {
                region: 0,
                area: 10,
                group: 0,
                zone: 0,
                word: 21,
                bit: 1,
            })
        );
        assert_eq!(
            FlagLocation::from_flag(PRETURN_FLAG),
            Some(FlagLocation {
                region: 0,
                area: 10,
                group: 0,
                zone: 0,
                word: 21,
                bit: 0,
            })
        );
    }

    #[test]
    fn rejects_invalid_event_flags() {
        assert!(FlagLocation::from_flag(100_000_000).is_none());
        assert!(FlagLocation::from_flag(9_000_000).is_none());
    }

    #[test]
    fn compose_word_sets_bits_for_disabled_features() {
        // flags: paper=bit2 flow=bit1 preturn=bit0, semantics: set bit = closed.
        let switches = CanonicalSwitches { paper_guard: false, flow: true, preturn: false };
        let word = compose_word(0, 0b111, &switches, 2, 1, 0);
        assert_eq!(word, 0b101);
        assert!(!bit_enabled(word, 2));
        assert!(bit_enabled(word, 1));
        assert!(!bit_enabled(word, 0));
    }

    #[test]
    fn compose_word_preserves_unrelated_bits() {
        let switches = CanonicalSwitches { paper_guard: true, flow: true, preturn: true };
        let word = compose_word(0x0000_1000, 0b111, &switches, 2, 1, 0);
        assert_eq!(word, 0x0000_1000);
    }

    #[test]
    fn zeroed_world_word_differs_from_disabled_canonical_by_multiple_bits() {
        // A fresh world segment reads as "all enabled" (0b000); with two
        // features closed the expected word differs in two bits, which the
        // reconcile path must classify as a restore, not a single click.
        let switches = CanonicalSwitches { paper_guard: false, flow: false, preturn: true };
        let expected = compose_word(0, 0b111, &switches, 2, 1, 0);
        assert_eq!(expected, 0b110);
        assert_eq!((expected ^ 0b000).count_ones(), 2);
    }

    #[test]
    fn area_number_lives_at_end_of_the_small_prefix() {
        // WorldAreaInfo: vftable(0x0) + u16(0x8) + u8(0xa) + area_number(0xb).
        assert_eq!(WORLD_AREA_NUMBER_OFFSET, 0x0b);
        assert_eq!(WORLD_AREA_BLOCK_LEN_OFFSET, 0x20);
        assert_eq!(WORLD_AREA_BLOCK_PTR_OFFSET, 0x28);
    }
}
