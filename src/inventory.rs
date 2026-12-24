//! Paper rows live only for one operation. The cap feature separately tracks
//! when to rescan its skills. No inventory pointer is retained for writing.

use std::sync::{
    Mutex,
    atomic::{AtomicU16, Ordering},
};

use crate::{game, memory};

// Serialize the mod's grant and spend operations, including their fresh scans.
static PAPER_WRITE: Mutex<()> = Mutex::new(());

pub const ENTRY_SIZE: usize = 16;
pub const SCAN_LEN: usize = 0x2000;
const FALLBACK_SCAN_LEN: usize = 0x1000;
pub const MAX_EMBLEM_ROWS: usize = 8;

// Inventory entries use packed ItemId. Weapons have category zero, including
// weapon 1000. Never strip the category when comparing or rechecking a row.
const GOODS: u32 = 0x4000_0000;
pub(crate) fn display_ids() -> [u32; 5] {
    static IDS: std::sync::OnceLock<[u32; 5]> = std::sync::OnceLock::new();
    *IDS.get_or_init(|| {
        let read = || {
            let exe = std::env::current_exe().ok()?;
            let path = exe.parent()?.join("BI-data/ids.txt");
            std::fs::read_to_string(path)
                .ok()?
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<Vec<u32>, _>>()
                .ok()?
                .try_into()
                .ok()
        };
        read().unwrap_or([675000, 676000, 660900, 661000, FLOW_SKILL])
    })
}
const FLOW_SKILL: u32 = 661100;

/// Only the optional native package requires learned skills. Cache the
/// installation mode, never the character's ownership across loads.
fn native_skills_enabled() -> bool {
    static NATIVE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *NATIVE.get_or_init(|| {
        std::env::current_exe().ok().is_some_and(|exe| {
            exe.parent().is_some_and(|dir| {
                dir.join(crate::step_startup::NATIVE_CONFIG).is_file() || dir.join("BI-data/ids.txt").is_file()
            })
        })
    })
}

static BLOCK_NATIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(crate) fn block_native_skills() {
    BLOCK_NATIVE.store(true, Ordering::Release);
}
pub(crate) fn native_blocked() -> bool {
    BLOCK_NATIVE.load(Ordering::Acquire)
}

pub fn flow_available() -> bool {
    if native_blocked() {
        return false;
    }
    !native_skills_enabled()
        || game::inventory_base().is_some_and(|base| {
            scan(base).is_some_and(|snapshot| snapshot.flow && game::inventory_base() == Some(base))
        })
}

pub fn sidestep_available(uid: u32) -> bool {
    if native_blocked() {
        return false;
    }
    if !native_skills_enabled() {
        return true;
    }
    let Some(base) = game::inventory_base() else {
        return false;
    };
    let index = match uid {
        crate::config::ASHINA_SIDESTEP => 0,
        crate::config::ASHINA_RIGHT_SIDESTEP => 1,
        _ => return false,
    };
    scan(base).is_some_and(|snapshot| snapshot.steps[index] && game::inventory_base() == Some(base))
}
pub const NORMAL_EMBLEM_GOODS_ID: u32 = GOODS | 1000;
pub const TEMP_EMBLEM_GOODS_ID: u32 = GOODS | 1001;

/// `virtualWeaponId` of SkillParam rows 75, 76, 175, 176 and 603
/// ("形代所持上限+1A" ... "+1E"). Learning one adds the row to the inventory.
pub const CAP_SKILL_ITEM_IDS: [u32; 5] = [650000, 650100, 650200, 650300, 650400];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventorySnapshot {
    pub base: usize,
    pub scan_len: usize,
    pub cap_skills: [bool; 5],
    pub steps: [bool; 2],
    pub flow: bool,
    pub temp: u16,
    pub normal: u16,
    pub temp_rows: [(usize, u16); MAX_EMBLEM_ROWS],
    pub normal_rows: [(usize, u16); MAX_EMBLEM_ROWS],
    pub temp_count: u8,
    pub normal_count: u8,
    pub overflow: bool,
    /// A complete scan ran and the paper-row list did not overflow.
    pub valid: bool,
}

impl InventorySnapshot {
    #[inline]
    #[allow(dead_code)]
    pub fn total(&self) -> u16 {
        self.temp.saturating_add(self.normal)
    }
}

/// Scan the inventory rows once and return a snapshot. `base` is
/// `InventoryData + 0x10`, exactly the address the old separate scanners used.
pub fn scan(base: usize) -> Option<InventorySnapshot> {
    let mut buffer = [0u8; SCAN_LEN];
    let scan_len = if memory::read_bytes(base, &mut buffer) {
        SCAN_LEN
    } else if memory::read_bytes(base, &mut buffer[..FALLBACK_SCAN_LEN]) {
        FALLBACK_SCAN_LEN
    } else {
        return None;
    };
    Some(scan_at(base, &buffer[..scan_len]))
}

fn scan_at(base: usize, bytes: &[u8]) -> InventorySnapshot {
    let mut snapshot = InventorySnapshot {
        base,
        scan_len: bytes.len(),
        valid: true,
        ..InventorySnapshot::default()
    };

    let ids = display_ids();
    for off in (0..bytes.len()).step_by(ENTRY_SIZE) {
        let item_id = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().expect("inventory item id"));
        let quantity = u16::from_le_bytes(bytes[off + 8..off + 10].try_into().expect("inventory quantity"));

        if let Some(slot) = CAP_SKILL_ITEM_IDS.iter().position(|&id| id == item_id) {
            snapshot.cap_skills[slot] = true;
        }

        match item_id {
            id if id == ids[4] => snapshot.flow = true,
            id if id == ids[0] => snapshot.steps[0] = true,
            id if id == ids[1] => snapshot.steps[1] = true,
            TEMP_EMBLEM_GOODS_ID => {
                snapshot.temp = snapshot.temp.saturating_add(quantity);
                let index = snapshot.temp_count as usize;
                if index < MAX_EMBLEM_ROWS {
                    snapshot.temp_rows[index] = (off, quantity);
                    snapshot.temp_count += 1;
                } else {
                    snapshot.overflow = true;
                }
            }
            NORMAL_EMBLEM_GOODS_ID => {
                snapshot.normal = snapshot.normal.saturating_add(quantity);
                let index = snapshot.normal_count as usize;
                if index < MAX_EMBLEM_ROWS {
                    snapshot.normal_rows[index] = (off, quantity);
                    snapshot.normal_count += 1;
                } else {
                    snapshot.overflow = true;
                }
            }
            _ => {}
        }
    }

    snapshot.valid = !snapshot.overflow;
    snapshot
}

/// Reject a snapshot if the bag changed during the read. A zero count is valid.
pub fn read_paper_stock() -> Option<InventorySnapshot> {
    let base = game::inventory_base()?;
    let snapshot = scan(base)?;
    (snapshot.valid && game::inventory_base() == Some(base)).then_some(snapshot)
}

/// Reserve the entire cost in one stack before modifying damage. Never
/// partially debit multiple stacks or overwrite a concurrently changed count.
fn reserve_from_rows(snapshot: &InventorySnapshot, cost: u16) -> bool {
    if cost == 0 || !snapshot.valid {
        return false;
    }
    let Some(&(off, quantity)) = snapshot.normal_rows[..snapshot.normal_count as usize]
        .iter()
        .find(|(_, quantity)| *quantity >= cost)
    else {
        return false;
    };
    let row = (snapshot.base + off) as *mut u8;
    if !(row as usize).is_multiple_of(2) || unsafe { memory::read_u32(row, 4) } != NORMAL_EMBLEM_GOODS_ID {
        return false;
    }
    let count = unsafe { AtomicU16::from_ptr(row.add(8).cast()) };
    if count
        .compare_exchange(quantity, quantity - cost, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }
    let mut check = [0u8; 6];
    let verified = memory::read_bytes(row as usize + 4, &mut check)
        && check[..4] == NORMAL_EMBLEM_GOODS_ID.to_le_bytes()
        && check[4..] == (quantity - cost).to_le_bytes();
    if !verified {
        log::warn!("paper guard: debit unverified, skipping mitigation without retry");
    }
    verified
}

pub fn reserve_emblems(owner: game::PlayerKey, cost: u16) -> bool {
    let _write = PAPER_WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(snapshot) = read_paper_stock() else {
        return false;
    };
    game::PlayerKey::current() == Some(owner) && reserve_from_rows(&snapshot, cost)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Grant {
    pub before: u16,
    pub after: u16,
    pub cap: u16,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GrantError {
    Unavailable,
    MissingRow,
    InvalidCap(u16),
    LayoutChanged,
    // A write already happened. Retrying could pay the same reward twice.
    Unverified,
}

pub fn add_emblems(gain: u16) -> Result<Grant, GrantError> {
    grant_emblems(None, gain)
}

pub fn refund_emblems(owner: game::PlayerKey, cost: u16) -> Result<Grant, GrantError> {
    grant_emblems(Some(owner), cost)
}

fn grant_emblems(owner: Option<game::PlayerKey>, gain: u16) -> Result<Grant, GrantError> {
    let _write = PAPER_WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let player = game::player_data().ok_or(GrantError::Unavailable)?;
    let snapshot = read_paper_stock().ok_or(GrantError::Unavailable)?;
    if game::player_data() != Some(player) || owner.is_some_and(|key| game::PlayerKey::current() != Some(key)) {
        return Err(GrantError::LayoutChanged);
    }
    let cap = unsafe { memory::read_u16(player as *const u8, game::PLAYER_EMBLEM_CAP_OFFSET) };
    grant_from_rows(&snapshot, cap, gain, read_paper_stock)
}

fn grant_from_rows(
    snapshot: &InventorySnapshot,
    cap: u16,
    gain: u16,
    readback: impl FnOnce() -> Option<InventorySnapshot>,
) -> Result<Grant, GrantError> {
    if !snapshot.valid {
        return Err(GrantError::Unavailable);
    }
    if !(5..=999).contains(&cap) {
        return Err(GrantError::InvalidCap(cap));
    }
    if snapshot.normal_count == 0 {
        return Err(GrantError::MissingRow);
    }
    let base = snapshot.base as *mut u8;
    let before = live_normal_total(base, snapshot).ok_or(GrantError::LayoutChanged)?;
    let add = roomed_gain(before, cap, gain);
    if add == 0 {
        return Ok(Grant {
            before,
            after: before,
            cap,
        });
    }
    if add_normal_row(base, snapshot, add) == 0 {
        return Err(GrantError::LayoutChanged);
    }
    let after = readback()
        .filter(|s| s.valid && s.base == snapshot.base && s.normal == before + add)
        .ok_or(GrantError::Unverified)?
        .normal;
    Ok(Grant { before, after, cap })
}

/// Sum the normal-paper rows as they are in memory right now.
fn live_normal_total(base: *const u8, snapshot: &InventorySnapshot) -> Option<u16> {
    let mut total = 0u16;
    for &(off, _) in &snapshot.normal_rows[..snapshot.normal_count as usize] {
        let item_id = unsafe { memory::read_u32(base, off + 4) };
        if item_id != NORMAL_EMBLEM_GOODS_ID {
            return None;
        }
        total = total.saturating_add(unsafe { memory::read_u16(base, off + 8) });
    }
    Some(total)
}

/// How many of `gain` fit under `cap` given the current normal total.
fn roomed_gain(total: u16, cap: u16, gain: u16) -> u16 {
    gain.min(cap.saturating_sub(total))
}

/// Add to the first normal-paper row after re-reading its item id, so a
/// stale layout cannot add paper dolls to an unrelated item.
fn add_normal_row(base: *mut u8, snapshot: &InventorySnapshot, gain: u16) -> u16 {
    for &(off, _) in &snapshot.normal_rows[..snapshot.normal_count as usize] {
        let item_id = unsafe { memory::read_u32(base as *const u8, off + 4) };
        if item_id != NORMAL_EMBLEM_GOODS_ID {
            continue;
        }
        let quantity = unsafe { memory::read_u16(base as *const u8, off + 8) };
        let add = gain.min(u16::MAX - quantity);
        if add == 0 {
            return 0;
        }
        let ptr = unsafe { base.add(off + 8).cast::<u16>() };
        if !ptr.is_aligned()
            || unsafe { AtomicU16::from_ptr(ptr) }
                .compare_exchange(quantity, quantity + add, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return 0;
        }
        return add;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_requires_its_own_skill_in_the_current_inventory() {
        let mut row = [0u8; ENTRY_SIZE];
        for id in [660900, 661000, 660800, GOODS | 2100, FLOW_SKILL, GOODS | FLOW_SKILL, 0] {
            row[4..8].copy_from_slice(&id.to_le_bytes());
            assert_eq!(scan_at(123, &row).flow, id == FLOW_SKILL);
        }
    }

    #[test]
    fn sidesteps_follow_learned_skills_when_inventory_address_is_reused() {
        let mut row = [0u8; ENTRY_SIZE];
        for (id, expected) in [
            (675000u32, [true, false]),
            (676000, [false, true]),
            (GOODS | 2922, [false, false]),
            (GOODS | 675000, [false, false]),
        ] {
            row[4..8].copy_from_slice(&id.to_le_bytes());
            assert_eq!(scan_at(123, &row).steps, expected);
        }
    }

    #[test]
    fn one_pass_collects_cap_skills_and_paper_rows() {
        let mut inventory = vec![0u8; SCAN_LEN];
        let base = inventory.as_mut_ptr() as usize;
        let write_row = |inventory: &mut [u8], index: usize, item_id: u32, quantity: u16| {
            let off = index * ENTRY_SIZE;
            inventory[off + 4..off + 8].copy_from_slice(&item_id.to_le_bytes());
            inventory[off + 8..off + 10].copy_from_slice(&quantity.to_le_bytes());
        };

        write_row(&mut inventory, 0, CAP_SKILL_ITEM_IDS[0], 1);
        write_row(&mut inventory, 3, NORMAL_EMBLEM_GOODS_ID, 12);
        write_row(&mut inventory, 5, TEMP_EMBLEM_GOODS_ID, 7);
        write_row(&mut inventory, 7, CAP_SKILL_ITEM_IDS[4], 1);

        let snapshot = scan_at(base, &inventory);
        assert!(snapshot.cap_skills[0]);
        assert!(snapshot.cap_skills[4]);
        assert_eq!(snapshot.normal, 12);
        assert_eq!(snapshot.temp, 7);
        assert_eq!(snapshot.total(), 19);
        assert!(snapshot.valid);
    }

    #[test]
    fn zero_paper_is_a_valid_snapshot_not_a_reason_to_rescan() {
        let inventory = vec![0u8; SCAN_LEN];
        let snapshot = scan_at(inventory.as_ptr() as usize, &inventory);
        assert_eq!(snapshot.total(), 0);
        assert!(!snapshot.overflow);
        assert!(snapshot.valid);
    }

    #[test]
    fn spending_only_touches_normal_rows() {
        let mut inventory = vec![0u8; SCAN_LEN];
        let base = inventory.as_mut_ptr() as usize;
        let write_row = |inventory: &mut [u8], index: usize, item_id: u32, quantity: u16| {
            let off = index * ENTRY_SIZE;
            inventory[off + 4..off + 8].copy_from_slice(&item_id.to_le_bytes());
            inventory[off + 8..off + 10].copy_from_slice(&quantity.to_le_bytes());
        };
        write_row(&mut inventory, 1, TEMP_EMBLEM_GOODS_ID, 2);
        write_row(&mut inventory, 2, NORMAL_EMBLEM_GOODS_ID, 5);

        let before = scan_at(base, &inventory);
        let spent = reserve_from_rows(&before, 3);
        let snapshot = scan_at(base, &inventory);
        assert!(spent);
        // Temporary paper dolls are never spent on mitigation.
        assert_eq!(snapshot.temp, 2);
        assert_eq!(snapshot.normal, 2);
        assert_eq!(snapshot.total(), 4);
    }

    #[test]
    fn insufficient_normal_stock_never_partially_charges() {
        let mut inventory = vec![0u8; SCAN_LEN];
        let base = inventory.as_mut_ptr() as usize;
        let write_row = |inventory: &mut [u8], index: usize, item_id: u32, quantity: u16| {
            let off = index * ENTRY_SIZE;
            inventory[off + 4..off + 8].copy_from_slice(&item_id.to_le_bytes());
            inventory[off + 8..off + 10].copy_from_slice(&quantity.to_le_bytes());
        };
        // Plenty of temporary paper, but only one normal: the cost cannot be
        // paid from the temporary row.
        write_row(&mut inventory, 1, TEMP_EMBLEM_GOODS_ID, 9);
        write_row(&mut inventory, 2, NORMAL_EMBLEM_GOODS_ID, 1);

        let before = scan_at(base, &inventory);
        let spent = reserve_from_rows(&before, 3);
        let snapshot = scan_at(base, &inventory);
        assert!(!spent);
        assert_eq!(snapshot.temp, 9);
        assert_eq!(snapshot.normal, 1);
    }

    #[test]
    fn weapon_collision_and_stale_counts_cannot_pay_for_guard() {
        let mut bag = vec![0u8; SCAN_LEN];
        let base = bag.as_mut_ptr() as usize;
        bag[4..8].copy_from_slice(&1000u32.to_le_bytes());
        bag[8] = 1;
        let weapon = scan_at(base, &bag);
        assert_eq!(weapon.normal_count, 0);
        assert!(!reserve_from_rows(&weapon, 1));
        assert_eq!(grant_from_rows(&weapon, 30, 1, || None), Err(GrantError::MissingRow));
        bag[20..24].copy_from_slice(&0x400003e8u32.to_le_bytes());
        bag[24] = 3;
        let stock = scan_at(base, &bag);
        assert_eq!(stock.normal, 3);
        assert!(reserve_from_rows(&stock, 1));
        assert!(!reserve_from_rows(&stock, 1));
        assert_eq!((bag[8], bag[24]), (1, 2));
        let paid = scan_at(base, &bag);
        grant_from_rows(&paid, 30, 1, || scan(base)).unwrap();
        assert_eq!((bag[8], bag[24]), (1, 3));
        bag[20..24].copy_from_slice(&1000u32.to_le_bytes());
        assert!(!reserve_from_rows(&stock, 1));
        assert_eq!(add_normal_row(base as *mut u8, &stock, 1), 0);
    }

    #[test]
    fn roomed_gain_stops_at_the_cap() {
        assert_eq!(roomed_gain(28, 30, 1), 1);
        assert_eq!(roomed_gain(29, 30, 1), 1);
        assert_eq!(roomed_gain(30, 30, 1), 0);
        assert_eq!(roomed_gain(31, 30, 1), 0);
        assert_eq!(roomed_gain(28, 30, 5), 2);
        assert_eq!(roomed_gain(0, 0, 1), 0);
    }

    #[test]
    fn live_total_reads_the_rows_not_the_cached_value() {
        let mut inventory = vec![0u8; SCAN_LEN];
        let base = inventory.as_mut_ptr() as usize;
        let off = 2 * ENTRY_SIZE;
        inventory[off + 4..off + 8].copy_from_slice(&NORMAL_EMBLEM_GOODS_ID.to_le_bytes());
        inventory[off + 8..off + 10].copy_from_slice(&10u16.to_le_bytes());

        let snapshot = scan_at(base, &inventory);
        inventory[off + 8..off + 10].copy_from_slice(&12u16.to_le_bytes());
        assert_eq!(live_normal_total(base as *const u8, &snapshot), Some(12));
    }

    #[test]
    fn adding_writes_the_normal_row() {
        let mut inventory = vec![0u8; SCAN_LEN];
        let base = inventory.as_mut_ptr() as usize;
        let write_row = |inventory: &mut [u8], index: usize, item_id: u32, quantity: u16| {
            let off = index * ENTRY_SIZE;
            inventory[off + 4..off + 8].copy_from_slice(&item_id.to_le_bytes());
            inventory[off + 8..off + 10].copy_from_slice(&quantity.to_le_bytes());
        };
        write_row(&mut inventory, 2, NORMAL_EMBLEM_GOODS_ID, 12);

        let snapshot = scan_at(base, &inventory);
        assert_eq!(add_normal_row(base as *mut u8, &snapshot, 2), 2);

        let off_normal = 2 * ENTRY_SIZE;
        assert_eq!(
            u16::from_le_bytes(inventory[off_normal + 8..off_normal + 10].try_into().unwrap()),
            14
        );
    }

    #[test]
    fn adding_refuses_a_stale_row_layout() {
        let mut inventory = vec![0u8; SCAN_LEN];
        let base = inventory.as_mut_ptr() as usize;
        let off = 3 * ENTRY_SIZE;
        inventory[off + 4..off + 8].copy_from_slice(&NORMAL_EMBLEM_GOODS_ID.to_le_bytes());

        let snapshot = scan_at(base, &inventory);
        // Corrupt the row after the scan: the id no longer matches.
        inventory[off + 4..off + 8].copy_from_slice(&TEMP_EMBLEM_GOODS_ID.to_le_bytes());
        assert_eq!(add_normal_row(base as *mut u8, &snapshot, 1), 0);
    }

    #[test]
    fn rebuild_moves_the_row_and_preserves_temporary_emblems() {
        let mut bag = vec![0u8; SCAN_LEN];
        let base = bag.as_mut_ptr() as usize;
        let missing = scan_at(base, &bag);
        assert_eq!(grant_from_rows(&missing, 30, 1, || None), Err(GrantError::MissingRow));
        bag[4..8].copy_from_slice(&NORMAL_EMBLEM_GOODS_ID.to_le_bytes());
        let old = scan_at(base, &bag);
        bag[4..8].copy_from_slice(&TEMP_EMBLEM_GOODS_ID.to_le_bytes());
        bag[8..10].copy_from_slice(&7u16.to_le_bytes());
        bag[20..24].copy_from_slice(&NORMAL_EMBLEM_GOODS_ID.to_le_bytes());
        assert_eq!(grant_from_rows(&old, 30, 1, || None), Err(GrantError::LayoutChanged));
        let fresh = scan_at(base, &bag);
        let grant = grant_from_rows(&fresh, 30, 1, || scan(base)).unwrap();
        assert_eq!((grant.before, grant.after), (0, 1));
        let current = scan_at(base, &bag);
        assert!(reserve_from_rows(&current, 1));
        let final_stock = scan_at(base, &bag);
        assert_eq!((final_stock.normal, final_stock.temp), (0, 7));
    }

    #[test]
    fn grant_checks_cap_and_reports_unconfirmed_writes() {
        let mut bag = vec![0u8; SCAN_LEN];
        let base = bag.as_mut_ptr() as usize;
        bag[4..8].copy_from_slice(&NORMAL_EMBLEM_GOODS_ID.to_le_bytes());
        bag[8..10].copy_from_slice(&29u16.to_le_bytes());
        let snapshot = scan_at(base, &bag);
        assert_eq!(
            grant_from_rows(&snapshot, 0, 1, || None),
            Err(GrantError::InvalidCap(0))
        );
        assert_eq!(grant_from_rows(&snapshot, 30, 3, || None), Err(GrantError::Unverified));
        let full = scan_at(base, &bag);
        assert_eq!(full.normal, 30);
        let result = grant_from_rows(&full, 30, 1, || panic!("wrote to full bag")).unwrap();
        assert_eq!((result.before, result.after), (30, 30));
    }
}
