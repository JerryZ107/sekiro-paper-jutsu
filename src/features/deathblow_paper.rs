//----------------------------------------------------------------------------
//
//  Deathblow paper (忍杀造纸)
//
//  A successful deathblow is the only attack that reaches a non-player target
//  with the game's "deathblow" HP damage (damage type 5). The DLL already taps
//  the damage reaction function for the paper-doll guard and the flow feature,
//  so this module only has to observe the same damage event:
//
//    * target is not the player            -> the player is the attacker;
//    * HP damage is deathblow-sized        -> a deathblow sample;
//    * the damage-info type byte is 5      -> exact deathblow match.
//
//  The damage type field is not documented for Sekiro 1.6. The probe learns it
//  from deathblow samples: every offset in [0x100, 0x2FF] whose byte is 5 in a
//  deathblow sample stays a candidate; offsets that disagree in a later sample
//  are dropped. A unique candidate locks the exact type byte. Until then the
//  feature uses the damage-size fallback, so the very first deathblow works and
//  the user never has to wait for the probe.
//
//  Paper-doll granting itself is deferred to `tick()` on the input thread: the
//  damage hook only queues the reward. It never writes the inventory.
//
//----------------------------------------------------------------------------

use std::{
    ffi::c_void,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::Instant,
};

use crate::{game, inventory, memory};

// SprjEventDamageInfo fields already used by the paper guard.
const INFO_TARGET_A: usize = 0x198;
const INFO_TARGET_B: usize = 0x280;
const INFO_HP_DAMAGE: usize = 0x1e0;

/// Damage-info bytes that may contain the 1-byte damage type.
const TYPE_SCAN_START: usize = 0x100;
const TYPE_SCAN_END: usize = 0x2ff;
const INFO_SCAN_LEN: usize = TYPE_SCAN_END + 1;

/// Official "deathblow damage" type id.
const DEATHBLOW_DAMAGE_TYPE: u8 = 5;

/// Default damage-size threshold used before the type byte is known. A vanilla
/// deathblow deals roughly 24000 raw HP damage (600x Kusabimaru), while normal
/// hits stay in the low thousands, so this is a safe separator.
const DEFAULT_THRESHOLD: i32 = 10_000;

/// One deathblow can emit several damage events for the same target. Collapse
/// repeats on the same target within this window into a single payout.
const DEDUP_WINDOW_MS: u64 = 500;

static INSTANCE: OnceLock<DeathblowPaper> = OnceLock::new();
// Each reward expires independently. Never retain an inventory address.
const GRANT_WINDOW_MS: u64 = 500;
static PENDING: Mutex<Vec<PendingGrant>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug)]
struct PendingGrant {
    player: u64,
    since: u64,
}

impl PendingGrant {
    fn current(&self, player: u64, now: u64) -> bool {
        self.player == player && now.saturating_sub(self.since) <= GRANT_WINDOW_MS
    }
}

static LAST_INFO: AtomicUsize = AtomicUsize::new(0);
static LAST_COUNTED_TARGET: AtomicU64 = AtomicU64::new(0);
static LAST_COUNTED_MS: AtomicU64 = AtomicU64::new(0);
static LOCKED_TYPE_OFFSET: AtomicUsize = AtomicUsize::new(0);
static PROBE: OnceLock<Mutex<TypeProbe>> = OnceLock::new();
static TIME_ORIGIN: OnceLock<Instant> = OnceLock::new();

#[inline]
fn now_ms() -> u64 {
    TIME_ORIGIN.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub struct DeathblowPaper {
    enabled: bool,
    gain: u16,
    threshold: i32,
    /// `auto` learns the damage-type byte; `threshold` never checks a type byte.
    learn_type: bool,
    debug: bool,
}

impl DeathblowPaper {
    fn from_text(text: &str) -> DeathblowPaper {
        let mut paper = DeathblowPaper {
            enabled: true,
            gain: 1,
            threshold: DEFAULT_THRESHOLD,
            learn_type: true,
            debug: false,
        };

        for line in text.lines() {
            let Some((key, value)) = split_kv(line) else {
                continue;
            };
            match key.trim().to_ascii_lowercase().as_str() {
                "忍杀造纸" | "deathblow paper" => paper.enabled = parse_bool(value),
                "忍杀造纸数量" | "deathblow paper amount" => {
                    if let Some(v) = parse_u16(value) {
                        paper.gain = v.min(99);
                    }
                }
                "忍杀造纸阈值" | "deathblow paper threshold" => {
                    if let Some(v) = parse_i32(value) {
                        paper.threshold = v.max(1);
                    }
                }
                "忍杀造纸判定" | "deathblow paper detection" => {
                    paper.learn_type = !matches!(
                        value.trim().to_ascii_lowercase().as_str(),
                        "阈值" | "threshold" | "伤害阈值"
                    );
                }
                "忍杀造纸调试日志" | "deathblow paper debug" => paper.debug = parse_bool(value),
                _ => {}
            }
        }

        log::warn!(
            "deathblow paper settings: enabled={} amount={} threshold={} learn_type={} debug={}",
            paper.enabled,
            paper.gain,
            paper.threshold,
            paper.learn_type,
            paper.debug
        );
        paper
    }
}

pub fn init_from_text(text: &str) {
    if INSTANCE.set(DeathblowPaper::from_text(text)).is_err() {
        log::warn!("deathblow paper: init called more than once");
    }
}

fn probe() -> &'static Mutex<TypeProbe> {
    PROBE.get_or_init(|| Mutex::new(TypeProbe::new()))
}

/// Called from the damage reaction detour, before the original function runs
/// and before the paper guard rewrites the HP-damage field.
pub fn observe_damage(damage_info: *mut c_void) {
    let Some(config) = INSTANCE.get() else {
        return;
    };
    if !config.enabled || damage_info.is_null() {
        return;
    }

    let addr = damage_info as usize;
    if LAST_INFO.load(Ordering::Relaxed) != addr {
        if !memory::is_valid_read_ptr(addr, INFO_SCAN_LEN) {
            return;
        }
        LAST_INFO.store(addr, Ordering::Relaxed);
    }

    let Some(player) = game::player_ins() else {
        return;
    };
    let player_addr = player as u64;
    let info = damage_info as *const u8;
    let target_a = unsafe { read_u64(info, INFO_TARGET_A) };
    let target_b = unsafe { read_u64(info, INFO_TARGET_B) };
    if target_a == 0 && target_b == 0 {
        // Not a character-to-character damage event (environment, script, ...).
        return;
    }
    if target_a == player_addr || target_b == player_addr {
        return;
    }
    let target = if target_a != 0 { target_a } else { target_b };

    let hp_damage = unsafe { memory::read_i32(info, INFO_HP_DAMAGE) };
    if hp_damage <= 0 {
        return;
    }
    if config.debug {
        log::debug!(
            "DEATHBLOW_PAPER sample hp={hp_damage} locked={}",
            LOCKED_TYPE_OFFSET.load(Ordering::Relaxed)
        );
    }

    let deathblow_sized = hp_damage >= config.threshold;

    if config.learn_type {
        let locked = LOCKED_TYPE_OFFSET.load(Ordering::Acquire);
        if locked != 0 {
            let damage_type = unsafe { info.add(locked).read() };
            if damage_type == DEATHBLOW_DAMAGE_TYPE {
                mark_pending(config, "type5", hp_damage, target, player_addr);
            } else if deathblow_sized {
                // The learned byte can be wrong or the type may not be filled
                // for every deathblow animation; keep the size fallback so a
                // deathblow is never silently lost.
                mark_pending(config, "size", hp_damage, target, player_addr);
            } else if config.debug {
                log::debug!("DEATHBLOW_PAPER skip type={damage_type} at 0x{locked:x} damage={hp_damage}");
            }
            return;
        }

        if !deathblow_sized {
            return;
        }

        // Not locked yet: learn from this deathblow sample and use the
        // damage-size fallback so the feature works from the first kill.
        let bytes = unsafe { std::slice::from_raw_parts(info, INFO_SCAN_LEN) };
        if let Ok(mut probe) = probe().lock() {
            if let Some(offset) = probe.learn_deathblow(bytes) {
                LOCKED_TYPE_OFFSET.store(offset, Ordering::Release);
                log::warn!(
                    "deathblow paper: damage-type byte locked at info+0x{offset:x} (type 5, {} samples)",
                    probe.deathblow_samples
                );
            } else if config.debug && probe.failed {
                log::warn!(
                    "deathblow paper: damage type 5 not found in info+0x{TYPE_SCAN_START:x}..0x{TYPE_SCAN_END:x}; using damage-size fallback"
                );
            } else if config.debug {
                log::debug!(
                    "DEATHBLOW_PAPER learning: {} candidates after {} samples",
                    probe.candidate_count(),
                    probe.deathblow_samples
                );
            }
        }
        mark_pending(config, "size", hp_damage, target, player_addr);
        return;
    }

    if deathblow_sized {
        mark_pending(config, "size", hp_damage, target, player_addr);
    }
}

fn mark_pending(config: &DeathblowPaper, reason: &str, hp_damage: i32, target: u64, player: u64) {
    // One deathblow may surface as several damage events on the same target.
    // Collapse repeats within the dedup window so it is paid once; a second
    // real deathblow on a different target is counted separately.
    let now = now_ms();
    let last_target = LAST_COUNTED_TARGET.load(Ordering::Acquire);
    let last_ms = LAST_COUNTED_MS.load(Ordering::Acquire);
    if last_target == target && now.saturating_sub(last_ms) < DEDUP_WINDOW_MS {
        if config.debug {
            log::debug!("DEATHBLOW_PAPER duplicate target={target:#x} damage={hp_damage}");
        }
        return;
    }
    LAST_COUNTED_TARGET.store(target, Ordering::Release);
    LAST_COUNTED_MS.store(now, Ordering::Release);
    PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(PendingGrant { player, since: now });
    if config.debug {
        log::info!("DEATHBLOW_PAPER detected reason={reason} damage={hp_damage} target={target:#x}");
    }
}

/// Only failures before a write can be retried. A full bag settles the reward.
pub fn tick() {
    let Some(config) = INSTANCE.get() else {
        return;
    };
    if !config.enabled {
        return;
    }
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if pending.is_empty() {
        return;
    }
    let player = game::player_ins().map(|p| p as u64);
    settle(&mut pending, config, player, now_ms(), inventory::add_emblems);
}

fn settle(
    pending: &mut Vec<PendingGrant>,
    config: &DeathblowPaper,
    player: Option<u64>,
    now: u64,
    grant: impl FnOnce(u16) -> Result<inventory::Grant, inventory::GrantError>,
) {
    let queued = pending.len();
    pending.retain(|item| player.is_some_and(|p| item.current(p, now)));
    let count = pending.len();
    if config.debug && queued != count {
        log::debug!("DEATHBLOW_PAPER expired or player changed count={}", queued - count);
    }
    if count == 0 || config.gain == 0 {
        pending.clear();
        return;
    }
    let gain = u16::try_from(count).unwrap_or(u16::MAX).saturating_mul(config.gain);
    match grant(gain) {
        Ok(result) => {
            if config.debug {
                log::info!(
                    "DEATHBLOW_PAPER grant requested={gain} added={} count={count} normal={}->{} cap={}",
                    result.after - result.before,
                    result.before,
                    result.after,
                    result.cap
                );
            }
        }
        Err(inventory::GrantError::Unverified) => {
            log::warn!("DEATHBLOW_PAPER write not confirmed requested={gain}, no retry");
        }
        Err(reason) => {
            if config.debug {
                log::debug!("DEATHBLOW_PAPER retry requested={gain} reason={reason:?}");
            }
            return;
        }
    }
    pending.clear();
}

/// Learning state for the undocumented damage-type byte.
struct TypeProbe {
    candidates: Vec<u16>,
    deathblow_samples: u32,
    failed: bool,
}

impl TypeProbe {
    fn new() -> TypeProbe {
        TypeProbe {
            candidates: (TYPE_SCAN_START as u16..=TYPE_SCAN_END as u16).collect(),
            deathblow_samples: 0,
            failed: false,
        }
    }

    fn candidate_count(&self) -> usize {
        self.candidates.len()
    }

    /// Intersect the candidate offsets with the offsets whose byte is `5` in
    /// this deathblow sample. A single survivor identifies the type byte.
    fn learn_deathblow(&mut self, bytes: &[u8]) -> Option<usize> {
        if bytes.len() <= TYPE_SCAN_END {
            return None;
        }
        if self.failed {
            return None;
        }
        self.deathblow_samples = self.deathblow_samples.saturating_add(1);
        self.candidates
            .retain(|&offset| bytes[offset as usize] == DEATHBLOW_DAMAGE_TYPE);
        if self.candidates.is_empty() {
            self.failed = true;
            return None;
        }
        if self.candidates.len() == 1 && self.deathblow_samples >= 2 {
            return Some(self.candidates[0] as usize);
        }
        None
    }
}

unsafe fn read_u64(base: *const u8, offset: usize) -> u64 {
    unsafe { u64::from_le((base.add(offset) as *const u64).read_unaligned()) }
}

fn split_kv(line: &str) -> Option<(&str, &str)> {
    let body = line.trim().trim_start_matches('#').trim();
    for sep in [':', '：'] {
        if let Some((key, value)) = body.split_once(sep) {
            return Some((key, value));
        }
    }
    None
}

fn parse_bool(raw: &str) -> bool {
    let value = raw.trim().to_ascii_lowercase();
    matches!(value.as_str(), "1" | "开" | "on" | "true" | "yes" | "是") || value.starts_with("开")
}

fn parse_u16(raw: &str) -> Option<u16> {
    raw.split_whitespace()
        .next()?
        .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '个')
        .parse::<u16>()
        .ok()
}

fn parse_i32(raw: &str) -> Option<i32> {
    raw.split_whitespace()
        .next()?
        .trim_end_matches(|c: char| c.is_ascii_alphabetic())
        .parse::<i32>()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(offsets: &[(usize, u8)]) -> Vec<u8> {
        let mut bytes = vec![0u8; INFO_SCAN_LEN + 8];
        for &(offset, value) in offsets {
            bytes[offset] = value;
        }
        bytes
    }

    #[test]
    fn probe_locks_the_type_byte_after_two_samples() {
        let mut probe = TypeProbe::new();
        // First deathblow also has an unrelated byte 5 at 0x120.
        let first = sample(&[(0x120, 5), (0x1c8, 5)]);
        assert_eq!(probe.learn_deathblow(&first), None);
        assert!(probe.candidate_count() > 1);

        let second = sample(&[(0x120, 1), (0x1c8, 5)]);
        assert_eq!(probe.learn_deathblow(&second), Some(0x1c8));
    }

    #[test]
    fn probe_reports_failure_when_type_is_missing() {
        let mut probe = TypeProbe::new();
        let bytes = sample(&[(0x1c8, 2)]);
        assert_eq!(probe.learn_deathblow(&bytes), None);
        assert!(probe.failed);
    }

    #[test]
    fn probe_ignores_short_buffers() {
        let mut probe = TypeProbe::new();
        assert_eq!(probe.learn_deathblow(&[0u8; 16]), None);
        assert_eq!(probe.deathblow_samples, 0);
    }

    #[test]
    fn shipped_zh_cfg_enables_the_feature() {
        let text = std::fs::read_to_string("res/battle_instinct_zh.cfg").expect("read zh cfg");
        let paper = DeathblowPaper::from_text(&text);
        assert!(paper.enabled);
        assert_eq!(paper.gain, 1);
        assert!(paper.learn_type);
        assert_eq!(paper.threshold, DEFAULT_THRESHOLD);
    }

    #[test]
    fn shipped_en_cfg_enables_the_feature() {
        let text = std::fs::read_to_string("res/battle_instinct.cfg").expect("read en cfg");
        let paper = DeathblowPaper::from_text(&text);
        assert!(paper.enabled);
        assert_eq!(paper.gain, 1);
    }

    #[test]
    fn cfg_can_disable_or_switch_to_threshold_mode() {
        let paper = DeathblowPaper::from_text(
            "# deathblow paper: off\ndeathblow paper amount: 3\ndeathblow paper detection: threshold\ndeathblow paper threshold: 24000\n",
        );
        assert!(!paper.enabled);
        assert_eq!(paper.gain, 3);
        assert!(!paper.learn_type);
        assert_eq!(paper.threshold, 24_000);

        let paper = DeathblowPaper::from_text("忍杀造纸: 关\n忍杀造纸判定: 阈值\n");
        assert!(!paper.enabled);
        assert!(!paper.learn_type);
    }

    #[test]
    fn retry_only_before_write_and_expire_each_reward_independently() {
        let config = DeathblowPaper::from_text("deathblow paper amount: 2");
        let mut pending = vec![PendingGrant { player: 7, since: 0 }];
        settle(&mut pending, &config, Some(7), 20, |_| {
            Err(inventory::GrantError::Unavailable)
        });
        assert_eq!(pending.len(), 1);
        pending.push(PendingGrant { player: 7, since: 400 });
        settle(&mut pending, &config, Some(7), 490, |gain| {
            assert_eq!(gain, 4);
            Err(inventory::GrantError::MissingRow)
        });
        settle(&mut pending, &config, Some(7), 510, |gain| {
            assert_eq!(gain, 2);
            Ok(inventory::Grant {
                before: 0,
                after: 2,
                cap: 30,
            })
        });
        assert!(pending.is_empty());
    }

    #[test]
    fn never_repay_full_or_unverified_grants() {
        let config = DeathblowPaper::from_text("");
        for result in [
            Ok(inventory::Grant {
                before: 30,
                after: 30,
                cap: 30,
            }),
            Err(inventory::GrantError::Unverified),
        ] {
            let mut pending = vec![PendingGrant { player: 7, since: 0 }];
            settle(&mut pending, &config, Some(7), 10, |_| result);
            settle(&mut pending, &config, Some(7), 20, |_| panic!("duplicate grant"));
            assert!(pending.is_empty());
        }
    }

    #[test]
    fn never_transfer_grants_between_players() {
        let config = DeathblowPaper::from_text("");
        for player in [None, Some(8)] {
            let mut pending = vec![PendingGrant { player: 7, since: 0 }];
            settle(&mut pending, &config, player, 10, |_| panic!("wrong player"));
            assert!(pending.is_empty());
        }
    }
}
