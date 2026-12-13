//----------------------------------------------------------------------------
//
// Paper-doll damage reduction (纸人减伤)
//
// Damage tier is based on raw HP damage / player max HP:
//   <= 10%  -> tier 0, no mitigation and no paper consumption
//   <= 40%  -> tier 1, cost 1, reduce 60%
//   <= 70%  -> tier 2, cost 2, reduce 60%
//   >  70%  -> tier 3, cost 3, reduce 60%
// Boundaries 10%, 40% and 70% belong to the lower tier.
//
// When there are not enough paper dolls:
//   tier 3, 2 dolls -> cost 2, reduce 30%
//   tier 3, 1 doll  -> cost 1, reduce 20%
//   tier 2, 1 doll  -> cost 1, reduce 30%
//   0 dolls         -> no reduction
//
// Only normal paper dolls (goods id 1000) pay for a hit. Temporary paper dolls
// (goods id 1001, fed by 纸人漂流) are never spent here: they stay available
// for prosthetic tools. The tier table above is therefore applied to the normal
// stock alone, so a short normal stock downgrades exactly as specified.
//
// The inventory is scanned by `inventory.rs`, one pass, and the row layout is
// cached. The stock itself is re-read from those live rows on every hit
// (`live_stock`), so a rebuilt inventory (save load, respawn, area change) can
// never answer with the previous inventory's paper count. Zero paper is a
// normal, persistent state: it must not be treated as a cache miss that
// triggers a full rescan on every damage event.
//
//----------------------------------------------------------------------------

use std::{
    ffi::c_void,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use crate::{game, inventory, memory};

const PLAYER_CURRENT_HP_OFFSET: usize = 0x18;
const PLAYER_MAX_HP_OFFSET: usize = 0x1c;
const CHR_CURRENT_HP_OFFSET: usize = 0x130;

/// Longest field read here is `DAMAGE_INFO_TARGET_OFFSET_B + 8` (0x288).
/// Probing the whole 0x400 range rejected any damage-info allocation that ends
/// shortly before a page boundary, which silently disabled mitigation for that
/// hit (and every retry, since the address was never cached).
const DAMAGE_INFO_SCAN_LEN: usize = 0x2a0;
const DAMAGE_INFO_HP_DAMAGE_OFFSET: usize = 0x1e0;
const DAMAGE_INFO_TARGET_OFFSET_A: usize = 0x198;
const DAMAGE_INFO_TARGET_OFFSET_B: usize = 0x280;

static INSTANCE: OnceLock<PaperGuard> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    One,
    Two,
    Three,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MitigationPlan {
    cost: u16,
    percent: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct PendingHit {
    raw_damage: i32,
    reduced_damage: i32,
    cost: u16,
    percent: u16,
    tier: Tier,
    /// Normal paper dolls available before the hit (temporary ones excluded).
    spendable_emblems: u16,
    temp_before: u16,
    normal_before: u16,
    max_hp: i32,
    hp_before: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct EmblemStock {
    temp: u16,
    normal: u16,
}

impl EmblemStock {
    /// Paper dolls that may pay for a hit: normal only. Temporary dolls are
    /// counted for the debug log but never spent on mitigation.
    fn spendable(self) -> u16 {
        self.normal
    }
}

struct PaperGuard {
    enabled: AtomicBool,
    debug: bool,
    /// Last damage-info pointer whose page range was already validated.
    last_damage_info: AtomicUsize,
    /// Packed `temp << 16 | normal` of the last stock seen on the damage path.
    /// Debug tracing for "the idol rest / paper pickup changed the stock".
    last_stock: AtomicUsize,
}

impl PaperGuard {
    fn from_text(text: &str) -> PaperGuard {
        let mut guard = PaperGuard {
            enabled: AtomicBool::new(true),
            debug: false,
            last_damage_info: AtomicUsize::new(0),
            last_stock: AtomicUsize::new(usize::MAX),
        };
        {
            for line in text.lines() {
                let Some((key, value)) = split_kv(line) else {
                    continue;
                };
                match key.trim().to_ascii_lowercase().as_str() {
                    "纸人减伤功能" | "paper guard" | "paper guard enabled" => {
                        guard.enabled.store(parse_bool(value), Ordering::Release);
                    }
                    "纸人减伤调试日志" | "paper guard debug" => {
                        guard.debug = parse_bool(value);
                    }
                    _ => {}
                }
            }
        }
        log::warn!(
            "paper guard settings: enabled={} debug={}",
            guard.enabled.load(Ordering::Acquire),
            guard.debug
        );
        guard
    }

    fn read_stock(&self) -> Option<EmblemStock> {
        // Full rescan on every hit: no cached row offsets, no cached counts.
        // After an idol rest / world reload the inventory can be rebuilt at the
        // same address with a different row layout, so a cached layout would
        // read the wrong row and answer "0 paper dolls" while the game shows a
        // full stock.
        let snapshot = inventory::read_paper_stock()?;
        if self.debug {
            let packed = ((snapshot.temp as usize) << 16) | snapshot.normal as usize;
            if self.last_stock.swap(packed, Ordering::AcqRel) != packed {
                log::info!(
                    "PAPER_STOCK temp={} normal={} base={:#x}",
                    snapshot.temp,
                    snapshot.normal,
                    snapshot.base
                );
                let base = snapshot.base as *const u8;
                for &off in &snapshot.normal_offsets[..snapshot.normal_count as usize] {
                    let item_id = unsafe { memory::read_u32(base, off + 4) } & 0x00ff_ffff;
                    let quantity = unsafe { memory::read_u16(base, off + 8) };
                    log::info!("PAPER_ROW normal off={off:#x} id={item_id} qty={quantity}");
                }
                for &off in &snapshot.temp_offsets[..snapshot.temp_count as usize] {
                    let item_id = unsafe { memory::read_u32(base, off + 4) } & 0x00ff_ffff;
                    let quantity = unsafe { memory::read_u16(base, off + 8) };
                    log::info!("PAPER_ROW temp off={off:#x} id={item_id} qty={quantity}");
                }
            }
        }
        Some(EmblemStock {
            temp: snapshot.temp,
            normal: snapshot.normal,
        })
    }
}

pub fn init_from_text(text: &str) {
    let guard = PaperGuard::from_text(text);
    if INSTANCE.set(guard).is_err() {
        log::warn!("paper guard: init called more than once");
    }
}

/// True when the cfg switch `纸人减伤调试日志` is on. Other modules use it to
/// keep their own diagnostics in sync with the paper-guard trace.
pub fn debug_enabled() -> bool {
    INSTANCE.get().is_some_and(|guard| guard.debug)
}

/// Called before the game's damage reaction function. Scales the HP-damage
/// field in place and returns enough information to spend paper afterwards.
pub fn prepare_damage(damage_info: *mut c_void, hp_before: i32) -> Option<PendingHit> {
    let guard = INSTANCE.get()?;
    if !guard.enabled.load(Ordering::Acquire) {
        return None;
    }
    if damage_info.is_null() {
        if guard.debug {
            log::info!("PAPER_SKIP info=null hp_before={hp_before}");
        }
        return None;
    }
    if hp_before <= 0 {
        // The player's ChrDataModule could not be resolved (or the player is
        // already dead). Without a valid "before" HP the guard cannot tell how
        // much was actually lost, so it stays out of the way and logs it.
        if guard.debug {
            log::info!("PAPER_SKIP hp_before={hp_before} (no player chr data)");
        }
        return None;
    }
    let damage_info_addr = damage_info as usize;
    if guard.last_damage_info.load(Ordering::Relaxed) != damage_info_addr {
        if !memory::is_valid_read_ptr(damage_info_addr, DAMAGE_INFO_SCAN_LEN) {
            if guard.debug {
                log::info!("PAPER_SKIP unreadable info={damage_info_addr:#x} len={DAMAGE_INFO_SCAN_LEN:#x}");
            }
            return None;
        }
        guard.last_damage_info.store(damage_info_addr, Ordering::Relaxed);
    }

    let info = damage_info.cast::<u8>();
    let raw_damage = unsafe { memory::read_i32(info, DAMAGE_INFO_HP_DAMAGE_OFFSET) };
    if raw_damage <= 0 {
        // No HP damage in the field the game applies (posture-only hit, or a
        // damage type that carries its HP value somewhere else).
        if guard.debug {
            log::info!("PAPER_SKIP raw={raw_damage} hp_before={hp_before} info={damage_info_addr:#x}");
        }
        return None;
    }

    let Some(player) = game::player_ins() else {
        if guard.debug {
            log::info!("PAPER_SKIP no player ins raw={raw_damage}");
        }
        return None;
    };
    let player_addr = player as u64;
    let target_a = unsafe { read_u64(info, DAMAGE_INFO_TARGET_OFFSET_A) };
    let target_b = unsafe { read_u64(info, DAMAGE_INFO_TARGET_OFFSET_B) };
    if target_a != player_addr && target_b != player_addr {
        if guard.debug {
            log::info!(
                "PAPER_SKIP target mismatch raw={raw_damage} info={damage_info_addr:#x} target_a={target_a:#x} target_b={target_b:#x} player={player_addr:#x}"
            );
        }
        return None;
    }

    let Some(player_data) = game::player_data() else {
        if guard.debug {
            log::info!("PAPER_SKIP no player data raw={raw_damage}");
        }
        return None;
    };
    let max_hp = unsafe { memory::read_u32(player_data as *const u8, PLAYER_MAX_HP_OFFSET) } as i32;
    if max_hp <= 0 {
        if guard.debug {
            log::info!("PAPER_SKIP max_hp={max_hp} raw={raw_damage}");
        }
        return None;
    }

    // A live player's HP can never exceed its maximum. Larger values (the
    // 10-digit / negative numbers seen while the game tears the player down on
    // death or loads a save) mean the ChrDataModule resolved to a stale or
    // unrelated object. Scaling this hit with such a value would corrupt the
    // damage field, and the HP restore in `finish_damage` would then write it
    // back as the player's HP.
    if hp_before > max_hp {
        if guard.debug {
            log::info!("PAPER_SKIP hp_before={hp_before} maxHp={max_hp} (bogus player HP)");
        }
        return None;
    }

    let Some(tier) = tier_for_damage(raw_damage, max_hp) else {
        if guard.debug {
            log::info!("PAPER_SKIP_LOW raw={raw_damage} maxHp={max_hp} threshold=10%");
        }
        return None;
    };

    let Some(stock) = guard.read_stock() else {
        // The cached inventory image is not valid for the current inventory
        // (loading screen, save just loaded, first hit after boot). Spending
        // from an unknown stock could write a stale base, so the hit is not
        // mitigated. This is logged separately from "really has 0 paper".
        if guard.debug {
            log::info!(
                "PAPER_SKIP_NOSTOCK tier={tier:?} raw={raw_damage} (inventory cache not ready)"
            );
        }
        return None;
    };
    let Some(plan) = plan_for(tier, stock.spendable()) else {
        if guard.debug {
            log::info!(
                "PAPER_SKIP tier={tier:?} raw={raw_damage} maxHp={max_hp} temp={} normal={} spendable={}",
                stock.temp,
                stock.normal,
                stock.spendable()
            );
        }
        return None;
    };

    let reduced_damage = reduce_damage(raw_damage, plan.percent);
    unsafe { memory::write_i32(info, DAMAGE_INFO_HP_DAMAGE_OFFSET, reduced_damage) };

    if guard.debug {
        log::info!(
            "PAPER_READY tier={tier:?} raw={raw_damage} maxHp={max_hp} temp={} normal={} spendable={} cost={} percent={} reduced={reduced_damage}",
            stock.temp,
            stock.normal,
            stock.spendable(),
            plan.cost,
            plan.percent
        );
    }

    Some(PendingHit {
        raw_damage,
        reduced_damage,
        cost: plan.cost,
        percent: plan.percent,
        tier,
        spendable_emblems: stock.spendable(),
        temp_before: stock.temp,
        normal_before: stock.normal,
        max_hp,
        hp_before,
    })
}

/// Called after the game's damage reaction function. If HP was actually lost,
/// spend the paper dolls that paid for this hit.
pub fn finish_damage(pending: Option<PendingHit>, chr_data: *mut u8, hp_after: i32) {
    let Some(pending) = pending else {
        return;
    };
    let Some(guard) = INSTANCE.get() else {
        return;
    };

    let actual_drop = (pending.hp_before - hp_after).max(0);
    if actual_drop == 0 {
        // The hit dealt no HP damage after the reaction (blocked, deflected or
        // a zero-damage animation). Nothing was actually mitigated, so nothing
        // is spent. Logged so "hit but no paper" can be told apart from a miss.
        if guard.debug {
            log::info!(
                "PAPER_NODROP tier={:?} raw={} reduced={} hp={} (no HP lost)",
                pending.tier,
                pending.raw_damage,
                pending.reduced_damage,
                hp_after
            );
        }
        return;
    }

    let expected_drop = pending.reduced_damage.min(pending.hp_before).max(0);
    let mut fallback_used = false;

    // Safety net: if the pre-scaled field was not honoured, restore the
    // difference immediately. This also covers the case where the hit was
    // lethal only because the unscaled damage was applied.
    if actual_drop > expected_drop {
        let target_hp = pending.hp_before.saturating_sub(expected_drop);
        // Never write a value above the player's maximum: a bogus "before" HP
        // would otherwise be restored as the new HP, leaving the player with a
        // huge health pool.
        if target_hp > hp_after && target_hp > 0 && target_hp <= pending.max_hp && !chr_data.is_null() {
            unsafe {
                memory::write_i32(chr_data, CHR_CURRENT_HP_OFFSET, target_hp);
                if let Some(player_data) = game::player_data() {
                    memory::write_i32(player_data as *mut u8, PLAYER_CURRENT_HP_OFFSET, target_hp);
                }
            }
            fallback_used = true;
        } else if guard.debug {
            log::info!(
                "PAPER_FALLBACK_REJECT target_hp={target_hp} hp_after={hp_after} maxHp={} actualDrop={actual_drop} expectedDrop={expected_drop}",
                pending.max_hp
            );
        }
    }

    let spent = inventory::spend_emblems(pending.cost);
    if guard.debug {
        let after = guard.read_stock().unwrap_or_default();
        log::info!(
            "PAPER_HIT tier={:?} raw={} maxHp={} spendable={} cost={} percent={} reduced={} hp={}->{} actualDrop={} expectedDrop={} fallback={} spent={} temp={}->{} normal={}->{}",
            pending.tier,
            pending.raw_damage,
            pending.max_hp,
            pending.spendable_emblems,
            pending.cost,
            pending.percent,
            pending.reduced_damage,
            pending.hp_before,
            hp_after,
            actual_drop,
            expected_drop,
            fallback_used,
            spent,
            pending.temp_before,
            after.temp,
            pending.normal_before,
            after.normal
        );
    }
    if spent < pending.cost {
        log::warn!(
            "paper guard: wanted to spend {} paper dolls but only spent {}",
            pending.cost,
            spent
        );
    }
}

fn tier_for_damage(raw_damage: i32, max_hp: i32) -> Option<Tier> {
    let raw = raw_damage.max(0) as u64;
    let max = max_hp.max(1) as u64;
    let scaled_damage = raw.saturating_mul(100);

    // Tier 0 includes 0% through 10%: no paper dolls are spent and the hit
    // is not altered. 10%, 40% and 70% belong to the lower tier.
    if scaled_damage <= max.saturating_mul(10) {
        return None;
    }
    Some(if scaled_damage <= max.saturating_mul(40) {
        Tier::One
    } else if scaled_damage <= max.saturating_mul(70) {
        Tier::Two
    } else {
        Tier::Three
    })
}

fn plan_for(tier: Tier, spendable_emblems: u16) -> Option<MitigationPlan> {
    match tier {
        Tier::One if spendable_emblems >= 1 => Some(MitigationPlan { cost: 1, percent: 60 }),
        Tier::Two if spendable_emblems >= 2 => Some(MitigationPlan { cost: 2, percent: 60 }),
        Tier::Two if spendable_emblems == 1 => Some(MitigationPlan { cost: 1, percent: 30 }),
        Tier::Three if spendable_emblems >= 3 => Some(MitigationPlan { cost: 3, percent: 60 }),
        Tier::Three if spendable_emblems == 2 => Some(MitigationPlan { cost: 2, percent: 30 }),
        Tier::Three if spendable_emblems == 1 => Some(MitigationPlan { cost: 1, percent: 20 }),
        _ => None,
    }
}

fn reduce_damage(raw_damage: i32, percent: u16) -> i32 {
    let raw = raw_damage.max(0) as i64;
    let mitigated = (raw * percent as i64 + 50) / 100;
    (raw - mitigated).clamp(0, raw) as i32
}

unsafe fn read_u64(base: *const u8, offset: usize) -> u64 {
    unsafe { u64::from_le((base.add(offset) as *const u64).read_unaligned()) }
}

fn split_kv(line: &str) -> Option<(&str, &str)> {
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

    #[test]
    fn damage_tiers_use_raw_damage_over_max_hp() {
        assert_eq!(tier_for_damage(100, 1000), None);
        assert_eq!(tier_for_damage(101, 1000), Some(Tier::One));
        assert_eq!(tier_for_damage(400, 1000), Some(Tier::One));
        assert_eq!(tier_for_damage(401, 1000), Some(Tier::Two));
        assert_eq!(tier_for_damage(700, 1000), Some(Tier::Two));
        assert_eq!(tier_for_damage(701, 1000), Some(Tier::Three));
        assert_eq!(tier_for_damage(1120, 1120), Some(Tier::Three));

        // Non-round max HP: 112/1120 is exactly 10% and stays tier 0;
        // 113/1120 is above 10% and enters tier 1.
        assert_eq!(tier_for_damage(112, 1120), None);
        assert_eq!(tier_for_damage(113, 1120), Some(Tier::One));
        assert_eq!(tier_for_damage(448, 1120), Some(Tier::One));
        assert_eq!(tier_for_damage(449, 1120), Some(Tier::Two));
        assert_eq!(tier_for_damage(784, 1120), Some(Tier::Two));
        assert_eq!(tier_for_damage(785, 1120), Some(Tier::Three));
    }

    #[test]
    fn full_paper_plan_uses_one_two_three_dolls() {
        assert_eq!(plan_for(Tier::One, 1).unwrap().cost, 1);
        assert_eq!(plan_for(Tier::Two, 2).unwrap().cost, 2);
        assert_eq!(plan_for(Tier::Three, 3).unwrap().cost, 3);
        assert_eq!(plan_for(Tier::One, 1).unwrap().percent, 60);
        assert_eq!(plan_for(Tier::Two, 5).unwrap().percent, 60);
        assert_eq!(plan_for(Tier::Three, 5).unwrap().percent, 60);
    }

    #[test]
    fn downgrade_plan_matches_specification() {
        assert_eq!(plan_for(Tier::One, 0), None);
        assert_eq!(plan_for(Tier::Two, 0), None);
        assert_eq!(plan_for(Tier::Three, 0), None);

        let p = plan_for(Tier::Two, 1).unwrap();
        assert_eq!((p.cost, p.percent), (1, 30));

        let p = plan_for(Tier::Three, 2).unwrap();
        assert_eq!((p.cost, p.percent), (2, 30));

        let p = plan_for(Tier::Three, 1).unwrap();
        assert_eq!((p.cost, p.percent), (1, 20));
    }

    #[test]
    fn reduction_rounds_to_nearest_integer() {
        assert_eq!(reduce_damage(169, 60), 68);
        assert_eq!(reduce_damage(394, 60), 158);
        assert_eq!(reduce_damage(169, 40), 101);
        assert_eq!(reduce_damage(169, 20), 135);
        assert_eq!(reduce_damage(1, 60), 0);
    }

    #[test]
    fn spendable_stock_ignores_temporary_dolls() {
        // Temporary dolls never pay for a hit, so they do not raise the tier's
        // affordable cost. A full temporary stock plus one normal still only
        // affords the one-doll downgrade of tier 3.
        assert_eq!(EmblemStock { temp: 9, normal: 30 }.spendable(), 30);
        assert_eq!(EmblemStock { temp: 9, normal: 1 }.spendable(), 1);
        assert_eq!(EmblemStock { temp: 9, normal: 0 }.spendable(), 0);
        assert_eq!(
            plan_for(Tier::Three, EmblemStock { temp: 9, normal: 1 }.spendable())
                .map(|plan| (plan.cost, plan.percent)),
            Some((1, 20))
        );
    }
}
