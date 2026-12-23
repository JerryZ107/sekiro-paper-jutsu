//----------------------------------------------------------------------------
//
//  Paper-doll (纸人 / Spirit Emblem) cap
//
//  Strict rule:
//      i = number of learned "形代所持上限" skills (A..E, SkillParam 75/76/175/176/603)
//      cap = 20 + 2 * i
//
//  The learned state is read from the shared, one-pass inventory snapshot:
//  learning one of these skills immediately adds its dummy weapon
//  (650000..650400) to the runtime inventory. There is no state file, no cfg
//  override and no inference from the old cap value.
//
//  Only this feature remembers which player's inventory it last scanned.
//  Paper counts and row locations are never reused.
//----------------------------------------------------------------------------

#[cfg(test)]
use std::{fs, path::Path};

use std::time::{Duration, Instant};

use crate::{
    game::{self, ID},
    inventory, memory, menu_probe,
};

/// Fixed acceptance rule: initial cap 20, +2 for each of the five skills.
const BASE_CAP: u32 = 20;
const PER_SKILL: u32 = 2;
const SKILL_COUNT: usize = 5;

/// PlayerData field used by the game for the live emblem cap.
const CAP_OFFSET: usize = game::PLAYER_EMBLEM_CAP_OFFSET;

// One follow-up after a load, plus confirmation only for decreases.
const LOAD_RECHECK: Duration = Duration::from_secs(1);
const CONFIRM_LOWER: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScanKey {
    player: usize,
    character: usize,
    base: usize,
    menu: u64,
    cap: u16,
}

impl ScanKey {
    fn current() -> Option<Self> {
        let player = game::player_data()?;
        Some(Self {
            player: player as usize,
            character: game::player_ins()? as usize,
            base: game::inventory_base()?,
            menu: menu_probe::menu_close_generation(),
            cap: unsafe { memory::read_u16(player.cast(), CAP_OFFSET) },
        })
    }
}

#[derive(Default)]
struct CapChecks {
    last: Option<ScanKey>,
    after_load: Option<Instant>,
    lower: Option<(ScanKey, [bool; SKILL_COUNT], Instant)>,
}

impl CapChecks {
    fn due(&self, key: ScanKey, now: Instant) -> bool {
        self.last != Some(key)
            || self.after_load.is_some_and(|deadline| now >= deadline)
            || self
                .lower
                .is_some_and(|(_, _, start)| now.duration_since(start) >= CONFIRM_LOWER)
    }

    fn record_scan(&mut self, key: ScanKey, now: Instant) {
        let loaded = self
            .last
            .is_none_or(|old| old.player != key.player || old.character != key.character || old.base != key.base);
        if loaded {
            self.after_load = Some(now + LOAD_RECHECK);
        } else if self.after_load.is_some_and(|deadline| now >= deadline) {
            self.after_load = None;
        }
        self.last = Some(key);
    }

    fn confirm(&mut self, key: ScanKey, skills: [bool; SKILL_COUNT], complete: bool, now: Instant) -> bool {
        self.record_scan(key, now);
        let target = BASE_CAP + PER_SKILL * count_found(&skills);
        if target >= u32::from(key.cap) {
            self.lower = None;
            return true;
        }
        // Never lower the cap using a truncated inventory or a missing paper
        // row. A genuine zero-skill save can still settle at 20 after load.
        if !complete {
            self.after_load = Some(now + LOAD_RECHECK);
            self.lower = None;
            return false;
        }
        match self.lower {
            Some((prev, flags, start)) if prev == key && flags == skills => {
                if now.duration_since(start) >= CONFIRM_LOWER {
                    self.lower = None;
                    return true;
                }
            }
            _ => self.lower = Some((key, skills, now)),
        }
        false
    }
}

pub struct Emblem {
    enabled: bool,
    last_i: Option<u32>,
    checks: CapChecks,
    warned_bad_cap: bool,
}

impl Emblem {
    #[cfg(test)]
    pub fn new(cfg: impl AsRef<Path>) -> Emblem {
        let text = fs::read_to_string(cfg.as_ref()).unwrap_or_default();
        Self::from_text(&text)
    }

    pub fn from_text(text: &str) -> Emblem {
        let mut emblem = Emblem {
            enabled: true,
            last_i: None,
            checks: CapChecks::default(),
            warned_bad_cap: false,
        };
        emblem.load(text);
        log::warn!(
            "emblem settings: enabled={} rule=cap {} + {} * i (i from cap skills)",
            emblem.enabled,
            BASE_CAP,
            PER_SKILL
        );
        emblem
    }

    fn load(&mut self, text: &str) {
        for line in text.lines() {
            let Some((key, value)) = split_kv(line) else {
                continue;
            };
            if matches!(
                key.trim().to_ascii_lowercase().as_str(),
                "纸人上限功能" | "paper cap fix"
            ) {
                self.enabled = parse_bool(value);
            }
        }
    }

    pub fn tick(&mut self) {
        if !self.enabled {
            return;
        }

        let Some(key) = ScanKey::current() else {
            self.checks = CapChecks::default();
            return;
        };
        let now = Instant::now();
        if !self.checks.due(key, now) {
            return;
        }
        let Some(snapshot) = inventory::scan(key.base).filter(|s| s.valid) else {
            self.checks.record_scan(key, now);
            self.checks.after_load = Some(now + LOAD_RECHECK);
            self.checks.lower = None;
            return;
        };
        // Ask the same native item lookup used by the binding filter about
        // missing skills. A fixed-size scan may stop before the last skill.
        let mut skills = snapshot.cap_skills;
        for (found, uid) in skills.iter_mut().zip(inventory::CAP_SKILL_ITEM_IDS) {
            if !*found {
                *found = uid.get_item_id().is_some();
            }
        }
        if ScanKey::current() != Some(key) {
            self.checks = CapChecks::default();
            return;
        }
        let complete = snapshot.scan_len == inventory::SCAN_LEN && snapshot.normal_count > 0;
        if !self.checks.confirm(key, skills, complete, now) {
            log::debug!(
                "emblem: defer decrease cap={} scanned={:?} verified={skills:?} bytes={} paper_rows={}",
                key.cap,
                snapshot.cap_skills,
                snapshot.scan_len,
                snapshot.normal_count
            );
            return;
        }
        self.apply(key.player as *mut u8, &skills);
        // Cache the post-write value. If the game restores its previous cap
        // before the next tick, that change must trigger a fresh lookup.
        let applied = unsafe { memory::read_u16(key.player as *const u8, CAP_OFFSET) };
        self.checks.last = Some(ScanKey { cap: applied, ..key });
    }

    fn apply(&mut self, player: *mut u8, cap_skills: &[bool; 5]) {
        let i = count_found(cap_skills);
        let target = BASE_CAP + PER_SKILL * i;
        let cur = unsafe { memory::read_u16(player, CAP_OFFSET) } as u32;

        // Reading something that is not a cap value usually means a bad offset;
        // never overwrite it.
        if !(5..=200).contains(&cur) {
            if !self.warned_bad_cap {
                self.warned_bad_cap = true;
                log::warn!("emblem: cap offset 0x{CAP_OFFSET:x} reads {cur} - not cap-like, skip writing");
            }
            return;
        }

        if self.last_i != Some(i) {
            log::warn!(
                "emblem: skills A={} B={} C={} D={} E={} -> i={} cap={}",
                cap_skills[0] as u8,
                cap_skills[1] as u8,
                cap_skills[2] as u8,
                cap_skills[3] as u8,
                cap_skills[4] as u8,
                i,
                target
            );
            self.last_i = Some(i);
        }

        if cur != target {
            unsafe { memory::write_u16(player, CAP_OFFSET, target as u16) };
            log::warn!("emblem: cap {} -> {} (i={})", cur, target, i);
        }
    }
}

fn count_found(found: &[bool; SKILL_COUNT]) -> u32 {
    found.iter().filter(|&&v| v).count() as u32
}

fn split_kv(line: &str) -> Option<(&str, &str)> {
    // Keys may be commented (`# paper cap fix: on`) or written bare.
    let body = line.trim().trim_start_matches('#').trim();
    for sep in [':', '：'] {
        if let Some((k, v)) = body.split_once(sep) {
            return Some((k, v));
        }
    }
    None
}

fn parse_bool(raw: &str) -> bool {
    let v = raw.trim().to_ascii_lowercase();
    matches!(v.as_str(), "1" | "开" | "on" | "true" | "yes" | "是") || v.starts_with("开")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::CAP_SKILL_ITEM_IDS;

    fn test_emblem() -> Emblem {
        Emblem::new("res/__no_such_cfg__.cfg")
    }

    #[test]
    fn formula_is_20_plus_2i() {
        for i in 0..=5u32 {
            assert_eq!(BASE_CAP + PER_SKILL * i, 20 + 2 * i);
        }
    }

    #[test]
    fn only_the_five_real_skill_items_are_counted() {
        assert_eq!(CAP_SKILL_ITEM_IDS, [650000, 650100, 650200, 650300, 650400]);
        assert_eq!(count_found(&[true, true, false, false, false]), 2);
        assert_eq!(count_found(&[true, true, false, true, false]), 3);
        assert_eq!(count_found(&[false; 5]), 0);
        assert_eq!(count_found(&[true; 5]), 5);
    }

    #[test]
    fn shipped_zh_cfg_enables_the_feature() {
        let mut emblem = test_emblem();
        emblem.load(&fs::read_to_string("res/battle_instinct_zh.cfg").expect("read cfg"));
        assert!(emblem.enabled);
    }

    #[test]
    fn commented_switch_still_parses() {
        let mut emblem = test_emblem();
        emblem.load("# paper cap fix: off\n");
        assert!(!emblem.enabled);
    }

    fn key(cap: u16) -> ScanKey {
        ScanKey {
            player: 1,
            character: 2,
            base: 3,
            menu: 0,
            cap,
        }
    }

    #[test]
    fn late_skills_are_rechecked_even_when_all_addresses_stay_the_same() {
        let mut checks = CapChecks::default();
        let start = Instant::now();
        let full = key(30);
        assert!(!checks.confirm(full, [false; 5], true, start));
        assert!(!checks.due(full, start + Duration::from_millis(16)));
        assert!(checks.due(full, start + LOAD_RECHECK));
        assert!(checks.confirm(full, [true; 5], true, start + LOAD_RECHECK));
        assert!(checks.lower.is_none());
        assert!(!checks.due(full, start + Duration::from_secs(60)));
        let mut checks = CapChecks::default();
        let low = key(20);
        assert!(checks.confirm(low, [false; 5], true, start));
        assert!(checks.due(low, start + LOAD_RECHECK));
        assert!(checks.confirm(low, [true; 5], true, start + LOAD_RECHECK));
        assert!(!checks.due(low, start + Duration::from_secs(60)));
    }

    #[test]
    fn zero_skill_save_can_lower_the_cap_after_stable_reads() {
        let mut checks = CapChecks::default();
        let start = Instant::now();
        let full = key(30);
        assert!(!checks.confirm(full, [false; 5], true, start));
        assert!(!checks.due(full, start + Duration::from_millis(999)));
        assert!(checks.confirm(full, [false; 5], true, start + CONFIRM_LOWER));
    }

    #[test]
    fn interrupted_or_incomplete_scans_do_not_confirm_a_decrease() {
        let mut checks = CapChecks::default();
        let start = Instant::now();
        let old = key(30);
        let new = ScanKey { character: 9, ..old };
        let empty = [false; 5];
        assert!(!checks.confirm(old, empty, true, start));
        assert!(checks.due(new, start));
        assert!(!checks.confirm(new, empty, true, start + CONFIRM_LOWER));
        assert!(!checks.confirm(new, empty, false, start + CONFIRM_LOWER * 2));
        assert!(!checks.confirm(new, empty, true, start + CONFIRM_LOWER * 3));
        assert!(!checks.confirm(new, [true, false, false, false, false], true, start + CONFIRM_LOWER * 4));
    }

    #[test]
    fn missing_paper_rechecks_until_two_complete_scans_confirm_decrease() {
        let mut checks = CapChecks::default();
        let start = Instant::now();
        let old = key(30);
        for i in 0..3 {
            let now = start + LOAD_RECHECK * i;
            assert!(checks.due(old, now));
            assert!(!checks.confirm(old, [false; 5], false, now));
            assert!(!checks.due(old, now + Duration::from_millis(100)));
        }
        let recovered = start + LOAD_RECHECK * 3;
        assert!(checks.due(old, recovered));
        assert!(!checks.confirm(old, [false; 5], true, recovered));
        assert!(checks.confirm(old, [false; 5], true, recovered + CONFIRM_LOWER));
    }

    #[test]
    fn menu_and_cap_changes_do_not_start_a_polling_loop() {
        let mut checks = CapChecks::default();
        let start = Instant::now();
        let full = key(30);
        assert!(checks.confirm(full, [true; 5], true, start));
        assert!(!checks.due(full, start + Duration::from_millis(500)));
        assert!(checks.due(full, start + LOAD_RECHECK));
        assert!(checks.confirm(full, [true; 5], true, start + LOAD_RECHECK));
        let menu = ScanKey { menu: 1, ..full };
        assert!(checks.due(menu, start + LOAD_RECHECK));
        assert!(checks.confirm(menu, [true; 5], true, start + LOAD_RECHECK));
        assert!(!checks.due(menu, start + Duration::from_secs(600)));
        let raised = ScanKey { cap: 31, ..menu };
        assert!(checks.due(raised, start + Duration::from_secs(2)));
        assert!(!checks.confirm(raised, [true; 5], true, start + Duration::from_secs(2)));
        assert!(checks.due(raised, start + Duration::from_secs(3)));
        assert!(checks.confirm(raised, [true; 5], true, start + Duration::from_secs(3)));
        assert!(!checks.due(raised, start + Duration::from_secs(600)));
    }

    #[test]
    fn reloading_restarts_the_single_follow_up_but_an_increase_is_immediate() {
        let mut checks = CapChecks::default();
        let start = Instant::now();
        let low = key(20);
        assert!(checks.confirm(low, [true; 5], true, start));
        let moved = ScanKey { base: 4, ..low };
        let reload = start + Duration::from_millis(700);
        assert!(checks.due(moved, reload));
        assert!(checks.confirm(moved, [false; 5], true, reload));
        assert!(!checks.due(moved, start + LOAD_RECHECK));
        assert!(checks.due(moved, reload + LOAD_RECHECK));
        assert!(checks.confirm(moved, [false; 5], true, reload + LOAD_RECHECK));
        assert!(!checks.due(moved, reload + Duration::from_secs(60)));
    }

    #[test]
    fn actual_cap_writes_follow_each_saves_skills() {
        let mut emblem = test_emblem();
        let mut player = [0u8; CAP_OFFSET + 2];
        player[CAP_OFFSET..].copy_from_slice(&15u16.to_le_bytes());
        for learned in [0, 1, 5, 0, 2, 5] {
            let mut skills = [false; SKILL_COUNT];
            skills[..learned].fill(true);
            emblem.apply(player.as_mut_ptr(), &skills);
            assert_eq!(
                unsafe { memory::read_u16(player.as_ptr(), CAP_OFFSET) },
                20 + 2 * learned as u16
            );
        }
    }
}
