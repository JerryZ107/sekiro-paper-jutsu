//! Paper rows live only for one operation. The cap feature separately tracks
//! when to rescan its skills. No inventory pointer is retained for writing.

use std::sync::Mutex;

use crate::{game, memory};

// Serialize the mod's grant and spend operations, including their fresh scans.
static PAPER_WRITE: Mutex<()> = Mutex::new(());

pub const ENTRY_SIZE: usize = 16;
pub const SCAN_LEN: usize = 0x2000;
const FALLBACK_SCAN_LEN: usize = 0x1000;
pub const MAX_EMBLEM_ROWS: usize = 8;

const GOODS: u32 = 0x4000_0000;
const ASHINA_TEXT: u32 = GOODS | 2922;

/// Only the optional native skills package requires the book. Cache the
/// installation mode, never the character's ownership across loads.
pub fn sidesteps_available() -> bool {
    static NATIVE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let native = NATIVE.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("mods/event/bi-ashina-book.flag")))
            .is_some_and(|path| path.is_file())
    });
    if !native {
        return true;
    }
    let Some(base) = game::inventory_base() else {
        return false;
    };
    scan(base).is_some_and(|snapshot| snapshot.ashina_text && game::inventory_base() == Some(base))
}
pub const NORMAL_EMBLEM_GOODS_ID: u32 = 1000;
pub const TEMP_EMBLEM_GOODS_ID: u32 = 1001;

/// `virtualWeaponId` of SkillParam rows 75, 76, 175, 176 and 603
/// ("形代所持上限+1A" ... "+1E"). Learning one adds the row to the inventory.
pub const CAP_SKILL_ITEM_IDS: [u32; 5] = [650000, 650100, 650200, 650300, 650400];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventorySnapshot {
    pub base: usize,
    pub scan_len: usize,
    pub cap_skills: [bool; 5],
    pub ashina_text: bool,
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

    for off in (0..bytes.len()).step_by(ENTRY_SIZE) {
        let packed = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().expect("inventory item id"));
        let item_id = packed & 0x00ff_ffff;
        let quantity = u16::from_le_bytes(bytes[off + 8..off + 10].try_into().expect("inventory quantity"));

        snapshot.ashina_text |= packed == ASHINA_TEXT && quantity > 0;
        if let Some(slot) = CAP_SKILL_ITEM_IDS.iter().position(|&id| id == item_id) {
            snapshot.cap_skills[slot] = true;
        }

        match item_id {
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

/// Spend from the current scan only. Never charge temporary paper.
fn spend_normal_from_rows(base: *mut u8, snapshot: &mut InventorySnapshot, cost: u16) -> u16 {
    if cost == 0 || !snapshot.valid {
        return 0;
    }

    let base = base as *const u8;
    let mut remaining = cost;
    let mut spent = 0u16;

    for &(off, _) in &snapshot.normal_rows[..snapshot.normal_count as usize] {
        if remaining == 0 {
            break;
        }
        let item_id = unsafe { memory::read_u32(base, off + 4) } & 0x00ff_ffff;
        if item_id != NORMAL_EMBLEM_GOODS_ID {
            // The item moved during this operation.
            break;
        }
        let quantity = unsafe { memory::read_u16(base, off + 8) };
        if quantity == 0 {
            continue;
        }
        let take = quantity.min(remaining);
        unsafe { memory::write_u16(base as *mut u8, off + 8, quantity - take) };
        // Check both the identity and the quantity before counting the debit.
        let mut row = [0u8; 6];
        if !memory::read_bytes(base as usize + off + 4, &mut row)
            || u32::from_le_bytes([row[0], row[1], row[2], row[3]]) & 0x00ff_ffff != NORMAL_EMBLEM_GOODS_ID
            || u16::from_le_bytes([row[4], row[5]]) != quantity - take
        {
            break;
        }
        remaining -= take;
        spent = spent.saturating_add(take);
        snapshot.normal = snapshot.normal.saturating_sub(take);
    }

    spent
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
    let _write = PAPER_WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let player = game::player_data().ok_or(GrantError::Unavailable)?;
    let snapshot = read_paper_stock().ok_or(GrantError::Unavailable)?;
    if game::player_data() != Some(player) {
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
        let item_id = unsafe { memory::read_u32(base, off + 4) } & 0x00ff_ffff;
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
        let item_id = unsafe { memory::read_u32(base as *const u8, off + 4) } & 0x00ff_ffff;
        if item_id != NORMAL_EMBLEM_GOODS_ID {
            continue;
        }
        let quantity = unsafe { memory::read_u16(base as *const u8, off + 8) };
        let add = gain.min(u16::MAX - quantity);
        if add == 0 {
            return 0;
        }
        unsafe { memory::write_u16(base, off + 8, quantity + add) };
        return add;
    }
    0
}

/// Spend normal paper dolls from a fresh scan of the inventory.
/// Temporary paper dolls are never spent.
pub fn spend_emblems(cost: u16) -> u16 {
    if cost == 0 {
        return 0;
    }
    let _write = PAPER_WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut snapshot) = read_paper_stock() else {
        return 0;
    };
    spend_normal_from_rows(snapshot.base as *mut u8, &mut snapshot, cost)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ashina_text_tracks_current_save_even_when_inventory_address_is_reused() {
        let mut row = [0u8; ENTRY_SIZE];
        row[4..8].copy_from_slice(&ASHINA_TEXT.to_le_bytes());
        assert!(!scan_at(123, &row).ashina_text);
        row[8] = 1;
        assert!(scan_at(123, &row).ashina_text);
        for other in [2922, GOODS | 2921, GOODS | 2923, 675000, 676000] {
            row[4..8].copy_from_slice(&other.to_le_bytes());
            assert!(!scan_at(123, &row).ashina_text);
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

        let mut snapshot = scan_at(base, &inventory);
        let spent = spend_normal_from_rows(base as *mut u8, &mut snapshot, 3);
        assert_eq!(spent, 3);
        // Temporary paper dolls are never spent on mitigation.
        assert_eq!(snapshot.temp, 2);
        assert_eq!(snapshot.normal, 2);
        assert_eq!(snapshot.total(), 4);
    }

    #[test]
    fn spending_stops_when_normal_rows_run_out() {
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

        let mut snapshot = scan_at(base, &inventory);
        let spent = spend_normal_from_rows(base as *mut u8, &mut snapshot, 3);
        assert_eq!(spent, 1);
        assert_eq!(snapshot.temp, 9);
        assert_eq!(snapshot.normal, 0);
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
        let mut current = scan_at(base, &bag);
        assert_eq!(spend_normal_from_rows(base as *mut u8, &mut current, 1), 1);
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
