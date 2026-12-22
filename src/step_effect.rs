//! Detect whether this process actually loaded the patched sidestep resources.
//!
//! A late file write can succeed while the running game already cached the old
//! player archives. Once the player reaches controllable gameplay, read the
//! loaded SprjChrTimeActModule table through the verified pointer chain:
//!   ChrIns -> +0x1FF8 module bag -> +0x10 TimeAct module -> +0x10 table
//! The table at +0x68 is a count and +0x70 points to sorted 0x48-byte entries
//! whose TimeAct id is at +0x30. The patched a00.tae adds ids 213305/213306.

use std::{thread, time::Duration};

use crate::memory;

const TIMEACT_TABLE_SLOT: usize = 0x10;
const TABLE_COUNT: usize = 0x68;
const TABLE_ENTRIES: usize = 0x70;
const ENTRY_STRIDE: usize = 0x48;
const ENTRY_ID: usize = 0x30;
/// 213305 is the left sidestep timeline, 213306 the mirrored right one.
pub(crate) const SIDESTEP_IDS: [u32; 2] = [213305, 213306];
const MAX_TABLE_ENTRIES: u32 = 100_000;

fn read_ptr(address: usize) -> Option<usize> {
    let mut raw = [0u8; 8];
    memory::read_bytes(address, &mut raw).then(|| u64::from_le_bytes(raw) as usize)
}

fn read_u32(address: usize) -> Option<u32> {
    let mut raw = [0u8; 4];
    memory::read_bytes(address, &mut raw).then(|| u32::from_le_bytes(raw))
}

#[derive(Debug, PartialEq, Eq)]
struct LoadedTable {
    count: u32,
    present: [bool; 2],
}

fn scan_entries(raw: &[u8], count: u32) -> Option<[bool; 2]> {
    if count == 0 || count > MAX_TABLE_ENTRIES || raw.len() != count as usize * ENTRY_STRIDE {
        return None;
    }
    let mut present = [false; 2];
    let mut previous = 0u32;
    for index in 0..count as usize {
        let at = index * ENTRY_STRIDE + ENTRY_ID;
        let id = u32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?);
        // The real table is sorted; this rejects a half-built or stale layout.
        if index > 0 && id < previous {
            return None;
        }
        previous = id;
        for (slot, wanted) in SIDESTEP_IDS.iter().enumerate() {
            if id == *wanted {
                present[slot] = true;
            }
        }
    }
    Some(present)
}

fn loaded_table() -> Option<LoadedTable> {
    let player = crate::game::player_ins()? as usize;
    let bag = read_ptr(player + crate::game::PLAYER_MODULE_REGISTRY_OFFSET)?;
    let module = read_ptr(bag + TIMEACT_TABLE_SLOT)?;
    let table = read_ptr(module + TIMEACT_TABLE_SLOT)?;
    let count = read_u32(table + TABLE_COUNT)?;
    if count == 0 || count > MAX_TABLE_ENTRIES {
        return None;
    }
    let entries = read_ptr(table + TABLE_ENTRIES)?;
    let len = (count as usize).checked_mul(ENTRY_STRIDE)?;
    let mut raw = vec![0u8; len];
    if !memory::read_bytes(entries, &mut raw) {
        return None;
    }
    let present = scan_entries(&raw, count)?;
    Some(LoadedTable { count, present })
}

/// Called only after the background worker wrote at least one file during this
/// launch. Wait for controllable gameplay, then inspect what the process loaded.
/// A popup is shown only when the new timelines are genuinely absent.
pub(crate) fn verify_after_late_write() {
    let spawned = thread::Builder::new()
        .name("sidestep-effect-check".into())
        .spawn(|| {
            loop {
                // Player data exists in menus too on some screens; wait for the
                // same ChrData-module signal used by the gameplay focus helper.
                if crate::game::player_chr_data_module().is_none() {
                    thread::sleep(Duration::from_millis(100));
                    continue;
                }
                // Let the freshly entered gameplay finish populating its tables.
                thread::sleep(Duration::from_millis(250));
                let Some(table) = loaded_table() else {
                    thread::sleep(Duration::from_millis(100));
                    continue;
                };
                if table.present == [true, true] {
                    log::warn!(
                        "sidestep: effect verified in this session: loaded animation table ({} entries) contains 213305/213306",
                        table.count
                    );
                } else {
                    log::warn!(
                        "sidestep: this session still uses old player resources: loaded animation table ({} entries) lacks 213305/213306; patched files take effect on next launch",
                        table.count
                    );
                    crate::notice::sidestep_ineffective_this_session();
                }
                return;
            }
        });
    if let Err(e) = spawned {
        log::error!("sidestep: failed to start effect check: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(ids: &[u32]) -> Vec<u8> {
        let mut raw = vec![0u8; ids.len() * ENTRY_STRIDE];
        for (index, id) in ids.iter().enumerate() {
            let at = index * ENTRY_STRIDE + ENTRY_ID;
            raw[at..at + 4].copy_from_slice(&id.to_le_bytes());
        }
        raw
    }

    #[test]
    fn sees_both_new_timelines_in_a_sorted_table() {
        let raw = table(&[401, 213304, 213305, 213306, 790010]);
        assert_eq!(scan_entries(&raw, 5), Some([true, true]));
    }

    #[test]
    fn old_table_is_reported_as_missing_both() {
        let raw = table(&[401, 213303, 213304, 790010]);
        assert_eq!(scan_entries(&raw, 4), Some([false, false]));
    }

    #[test]
    fn rejects_empty_or_unsorted_tables() {
        assert_eq!(scan_entries(&[], 0), None);
        let raw = table(&[213306, 213305]);
        assert_eq!(scan_entries(&raw, 2), None);
        assert_eq!(scan_entries(&raw, 1), None);
    }
}
