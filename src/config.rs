use std::{collections::HashMap, fs, io, path::Path};

use crate::{frame::Frames, game::UID, input::unpack_tokens};

/// Tail key of a prosthetic combo: `q`/`t`, or `r`/`l`/`e`/`f`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ToolTail {
    /// In-game「切换忍具」(action 0x400).
    Switch,
    /// In-game「使用忍具」(USE_PROSTHETIC).
    Use,
    Block,
    Attack,
    Interact,
    Grapple,
    Jump,
    Sprint,
    Crouch,
}

/// First key of a prosthetic combo. `t` cannot be first; `q` can.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ToolFirst {
    Up,
    Right,
    Down,
    Left,
    Block,
    Attack,
    Interact,
    Grapple,
    Jump,
    Sprint,
    Crouch,
    /// `q` as first key (e.g. `qt`).
    Switch,
}

/// Editor-only UID. Never pass this to the game's item or equip functions.
pub const ASHINA_SIDESTEP: UID = 9901;
pub const ASHINA_RIGHT_SIDESTEP: UID = 9902;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepSide {
    Left,
    Right,
}

/// What a bound key sequence releases.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Release {
    /// Combat art: equip the art slot, then inject BLOCK+ATTACK.
    Art(UID),
    /// Innate movement art, independent of inventory and the equipped slot.
    Sidestep(StepSide),
    /// Prosthetic tool: equip/activate the tool, then inject USE_PROSTHETIC.
    Tool(UID),
}

impl Release {
    #[inline(always)]
    pub fn uid(self) -> UID {
        match self {
            Release::Sidestep(StepSide::Left) => ASHINA_SIDESTEP,
            Release::Sidestep(StepSide::Right) => ASHINA_RIGHT_SIDESTEP,
            Release::Art(uid) | Release::Tool(uid) => uid,
        }
    }
}

/// Total slots for the unified binding table: three 4-bit token nibbles.
pub const COMBO_SLOTS: usize = 16 * 16 * 16;

/// One fixed table for combat-art and prosthetic bindings.
///
/// The key is the packed token sequence ([`crate::input::pack_tokens`]): one
/// nibble for a bare `q`/`t` binding, two for a pair, three for a triple, and
/// the ranges never overlap. Combat arts and prosthetics share the table, so a
/// single lookup per candidate length covers both categories.
#[derive(Clone)]
pub struct ComboBindings {
    entries: [Option<Release>; COMBO_SLOTS],
}

impl Default for ComboBindings {
    fn default() -> Self {
        Self::new()
    }
}

impl ComboBindings {
    pub fn new() -> Self {
        ComboBindings {
            entries: [None; COMBO_SLOTS],
        }
    }

    #[inline(always)]
    pub fn get(&self, key: u16) -> Option<Release> {
        self.entries[key as usize]
    }

    #[inline(always)]
    pub fn is_bound(&self, key: u16) -> bool {
        self.entries[key as usize].is_some()
    }

    pub fn insert(&mut self, key: u16, release: Release) -> Option<Release> {
        self.entries[key as usize].replace(release)
    }

    pub fn retain<F: FnMut(Release) -> bool>(&mut self, mut keep: F) {
        for entry in &mut self.entries {
            if let Some(release) = *entry {
                if !keep(release) {
                    *entry = None;
                }
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (u16, Release)> + '_ {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(key, entry)| entry.map(|release| (key as u16, release)))
    }

    pub fn values(&self) -> impl Iterator<Item = Release> + '_ {
        self.entries.iter().filter_map(|entry| *entry)
    }

    pub fn len(&self) -> usize {
        self.entries.iter().filter(|entry| entry.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.iter().all(Option::is_none)
    }

    /// Config-time masks for the matcher's pending predicates: tokens that can
    /// start a 2+ key binding, and the `(first, second)` pairs of three-key
    /// bindings. Rebuilt whenever the effective table changes.
    pub fn prefix_masks(&self) -> (u16, [u64; 3]) {
        let mut prefix1 = 0u16;
        let mut prefix2 = [0u64; 3];
        for (key, _) in self.iter() {
            let (tokens, len) = unpack_tokens(key);
            if len < 2 {
                continue;
            }
            prefix1 |= 1u16 << (tokens[0] - 1);
            if len >= 3 {
                let index = (tokens[0] as usize - 1) * 13 + (tokens[1] as usize - 1);
                prefix2[index / 64] |= 1u64 << (index % 64);
            }
        }
        (prefix1, prefix2)
    }
}

/// The three global combo windows in milliseconds, i.e. the unit the in-game
/// editor and the keybind JSON use. `Config` keeps them as 60 fps frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComboWindows {
    pub pair_ms: u32,
    pub stage_ms: u32,
    pub tail_ms: u32,
}

impl Default for ComboWindows {
    fn default() -> Self {
        ComboWindows {
            pair_ms: seconds_to_ms(DEFAULT_PAIR_WINDOW_SECS),
            stage_ms: seconds_to_ms(DEFAULT_STAGE_WINDOW_SECS),
            tail_ms: seconds_to_ms(DEFAULT_TAIL_WINDOW_SECS),
        }
    }
}

impl ComboWindows {
    /// Window values currently in effect for `config` (frames -> ms).
    pub fn from_config(config: &Config) -> ComboWindows {
        ComboWindows {
            pair_ms: frames_to_ms(config.pair_combo_max_age),
            stage_ms: frames_to_ms(config.stage_combo_max_age),
            tail_ms: frames_to_ms(config.tail_combo_max_age),
        }
    }

    pub fn apply_to(self, config: &mut Config) {
        config.pair_combo_max_age = ms_to_frames(self.pair_ms);
        config.stage_combo_max_age = ms_to_frames(self.stage_ms);
        config.tail_combo_max_age = ms_to_frames(self.tail_ms);
    }
}

fn seconds_to_ms(secs: f32) -> u32 {
    (secs * 1000.0).round() as u32
}

fn frames_to_ms(frames: u16) -> u32 {
    // Round to the nearest millisecond at 60 fps.
    (u32::from(frames) * 1000 + 30) / 60
}

fn ms_to_frames(ms: u32) -> u16 {
    ((ms as f32 * RL_WINDOW_FPS / 1000.0).round().clamp(1.0, 300.0)) as u16
}

/// Smallest accepted combo window in milliseconds (0.01s).
pub const MIN_COMBO_WINDOW_MS: u32 = 10;
/// Largest accepted combo window in milliseconds (5s).
pub const MAX_COMBO_WINDOW_MS: u32 = 5000;

/// Default two-key combo window (first → last key) in seconds @60fps.
pub const DEFAULT_PAIR_WINDOW_SECS: f32 = 0.3;
/// Default three-key first → middle window in seconds @60fps.
pub const DEFAULT_STAGE_WINDOW_SECS: f32 = 0.3;
/// Default three-key middle → tail window in seconds @60fps.
pub const DEFAULT_TAIL_WINDOW_SECS: f32 = 1.0;
/// After releasing the last art key, wait this long before flushing a queued art (@60fps).
pub const DEFAULT_ART_QUEUE_DELAY_SECS: f32 = 0.3;
const RL_WINDOW_FPS: f32 = 60.0;

/// Convert cfg seconds to frame budget (same 60fps basis as other combo windows).
pub fn combo_window_secs_to_frames(secs: f32) -> u16 {
    (secs * RL_WINDOW_FPS).round().clamp(1.0, 300.0) as u16
}

/// Queue flush delay frames; `0s` = flush on the same frame busy ends.
pub fn art_queue_delay_secs_to_frames(secs: f32) -> u16 {
    (secs * RL_WINDOW_FPS).round().clamp(0.0, 300.0) as u16
}

/// Default prosthetic multi-hit lock after releasing the tail key (@60fps basis for secs).
pub const DEFAULT_TOOL_MULTI_LOCK_SECS: f32 = 1.0;

pub fn tool_multi_lock_secs_to_frames(secs: f32) -> u16 {
    if secs <= 0.0 {
        0
    } else {
        (secs * RL_WINDOW_FPS).round().clamp(1.0, 300.0) as u16
    }
}

#[derive(Clone)]
pub struct Config {
    /// Unified two- and three-key bindings (combat arts and prosthetics).
    pub combos: ComboBindings,
    /// Unique bare-`t` prosthetic (default after other tools are released).
    pub tool_on_t: Option<UID>,
    /// Unique bare-`q` prosthetic (same fire style as bare `t`; does not become return-default).
    pub tool_on_q: Option<UID>,
    /// Two-key combos (arts and prosthetics alike): max frames between the
    /// first and the last key (@60fps).
    pub pair_combo_max_age: u16,
    /// Three-key combos: max frames between the first and the middle key.
    pub stage_combo_max_age: u16,
    /// Three-key combos: max frames between the middle and the last key.
    pub tail_combo_max_age: u16,
    /// After last-key release, frames before flushing a queued combat art (@60fps).
    pub art_queue_delay_frames: u16,
    /// Startup progress console (`# 启动信息print窗口`).
    pub boot_console: bool,
    /// Per-UID multi-hit lock after tail release (inline `↑q-0.5s` / `↑q-多段触发时限0.5s`).
    pub tool_multi_lock_secs: HashMap<UID, f32>,
}

impl Config {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Config> {
        // Do not uppercase the whole file: art tokens use lowercase r/l/e/f/q/t.
        Ok(fs::read_to_string(path)?.into())
    }

    /// Binding for a packed key sequence; `None` = unbound.
    #[inline(always)]
    pub fn resolve(&self, key: u16) -> Option<Release> {
        self.combos.get(key)
    }

    /// Whether a packed key sequence is bound.
    #[inline(always)]
    pub fn is_bound(&self, key: u16) -> bool {
        self.combos.is_bound(key)
    }

    /// Insert one binding; returns the previous binding for the same sequence.
    #[cfg(test)]
    pub fn bind(&mut self, key: u16, release: Release) -> Option<Release> {
        self.combos.insert(key, release)
    }

    /// The cfg fields below are stored as 60 fps frame budgets. These
    /// accessors return them as `Frames` so callers scale them to the measured
    /// game framerate instead of hard-coding 60 fps behaviour.
    pub fn pair_window(&self) -> Frames {
        Frames::standard(self.pair_combo_max_age)
    }

    pub fn stage_window(&self) -> Frames {
        Frames::standard(self.stage_combo_max_age)
    }

    pub fn tail_window(&self) -> Frames {
        Frames::standard(self.tail_combo_max_age)
    }

    pub fn art_queue_delay(&self) -> Frames {
        Frames::standard(self.art_queue_delay_frames)
    }

    fn tool_lock_secs(&self, uid: Option<UID>) -> f32 {
        uid.and_then(|id| self.tool_multi_lock_secs.get(&id).copied())
            .unwrap_or(DEFAULT_TOOL_MULTI_LOCK_SECS)
    }

    /// Lock window for re-triggering the same prosthetic after releasing the tail key.
    pub fn tool_lock(&self, uid: Option<UID>) -> Frames {
        Frames::standard(tool_multi_lock_secs_to_frames(self.tool_lock_secs(uid)))
    }

    /// The same multi-hit lock value in milliseconds, used by the JSON/UI layer.
    pub fn tool_lock_ms(&self, uid: Option<UID>) -> u32 {
        let secs = self.tool_lock_secs(uid);
        if secs <= 0.0 {
            0
        } else {
            (secs * 1000.0).round().clamp(1.0, 300_000.0) as u32
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            combos: ComboBindings::new(),
            tool_on_t: None,
            tool_on_q: None,
            pair_combo_max_age: combo_window_secs_to_frames(DEFAULT_PAIR_WINDOW_SECS),
            stage_combo_max_age: combo_window_secs_to_frames(DEFAULT_STAGE_WINDOW_SECS),
            tail_combo_max_age: combo_window_secs_to_frames(DEFAULT_TAIL_WINDOW_SECS),
            art_queue_delay_frames: art_queue_delay_secs_to_frames(DEFAULT_ART_QUEUE_DELAY_SECS),
            boot_console: false,
            tool_multi_lock_secs: HashMap::new(),
        }
    }
}

impl<S: AsRef<str>> From<S> for Config {
    fn from(value: S) -> Config {
        let mut config = Config::default();
        for line in value.as_ref().lines() {
            if let Some(secs) = parse_pair_window_comment(line) {
                config.pair_combo_max_age = combo_window_secs_to_frames(secs);
                continue;
            }
            if let Some(secs) = parse_stage_window_comment(line) {
                config.stage_combo_max_age = combo_window_secs_to_frames(secs);
                continue;
            }
            if let Some(secs) = parse_tail_window_comment(line) {
                config.tail_combo_max_age = combo_window_secs_to_frames(secs);
                continue;
            }
            if let Some(secs) = parse_art_queue_delay_comment(line) {
                config.art_queue_delay_frames = art_queue_delay_secs_to_frames(secs);
                continue;
            }
            if let Some(v) = crate::cfg_meta::parse_boot_console_comment(line) {
                config.boot_console = v;
                continue;
            }
            // cfg 不再解析任何搓招键位：键位的唯一来源是 battle_instinct_keybinds.json。
            // 携带招式名的编号行仍保留，供 UI 的 parse_names 单独读取。
        }
        config
    }
}

/// `# 连招双键时限: 0.3s` / `# combo pair window: 0.3s`. The old `rl触发时限` and
/// `忍具触发时限` names are accepted as aliases: every two-key binding now shares
/// one window, so they all write the same value.
fn parse_pair_window_comment(line: &str) -> Option<f32> {
    parse_window_secs_comment(
        line,
        &[
            "连招双键时限",
            "combo pair window",
            "rl触发时限",
            "rl window",
            "忍具触发时限",
            "tool trigger window",
        ],
        false,
    )
}

/// `# 连招首中时限: 0.3s` / `# combo first-middle window: 0.3s`.
fn parse_stage_window_comment(line: &str) -> Option<f32> {
    parse_window_secs_comment(line, &["连招首中时限", "combo first-middle window"], false)
}

/// `# 连招中尾时限: 1s` / `# combo middle-tail window: 1s`.
fn parse_tail_window_comment(line: &str) -> Option<f32> {
    parse_window_secs_comment(line, &["连招中尾时限", "combo middle-tail window"], false)
}

/// `# 武技排队等待: 0.3s` or `# art queue delay: 0.3s` (`0s` = flush immediately).
fn parse_art_queue_delay_comment(line: &str) -> Option<f32> {
    parse_window_secs_comment(line, &["武技排队等待", "art queue delay"], true)
}

fn parse_window_secs_comment(line: &str, keys: &[&str], allow_zero: bool) -> Option<f32> {
    let text = line.trim();
    if !text.starts_with('#') {
        return None;
    }
    let body = text.trim_start_matches('#').trim();
    let key = body.split([':', '：']).next()?.trim().to_ascii_lowercase();
    if !keys.iter().any(|k| key == k.to_ascii_lowercase()) {
        return None;
    }
    let rest = body.split([':', '：']).nth(1)?.trim();
    let num: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let secs = num.parse::<f32>().ok()?;
    if allow_zero {
        (secs >= 0.0).then_some(secs)
    } else {
        (secs > 0.0).then_some(secs)
    }
}

#[cfg(test)]
mod test {
    use crate::config::{ComboWindows, Config, Release, combo_window_secs_to_frames};
    use crate::input::{ArtToken, pack_tokens};

    fn key(tokens: &[ArtToken]) -> u16 {
        pack_tokens(tokens)
    }

    #[test]
    fn test_boot_console_comment() {
        use crate::cfg_meta::parse_boot_console_comment;

        assert_eq!(parse_boot_console_comment("# 启动信息print窗口: 关"), Some(false));
        assert_eq!(parse_boot_console_comment("# 启动窗口: 关"), Some(false));
        assert_eq!(parse_boot_console_comment("# boot console: on"), Some(true));
        let config = Config::from("# 启动信息print窗口: 开\n7100 x ee");
        assert!(config.boot_console);
        assert!(!Config::default().boot_console);
    }

    #[test]
    fn three_combo_windows_are_configurable_and_shared() {
        let config = Config::from(concat!(
            "# 连招双键时限: 0.2s\n",
            "# 连招首中时限: 0.25s\n",
            "# 连招中尾时限: 1.5s\n",
        ));
        assert_eq!(config.pair_combo_max_age, 12);
        assert_eq!(config.stage_combo_max_age, 15);
        assert_eq!(config.tail_combo_max_age, 90);

        assert_eq!(Config::default().pair_combo_max_age, 18);
        assert_eq!(Config::default().stage_combo_max_age, 18);
        assert_eq!(Config::default().tail_combo_max_age, 60);
        assert_eq!(config.pair_window().as_standard(), 12);
    }

    #[test]
    fn english_combo_window_keys_are_accepted() {
        let config = Config::from(concat!(
            "# combo pair window: 0.15\n",
            "# combo first-middle window: 0.35\n",
            "# combo middle-tail window: 2s\n",
        ));
        assert_eq!(config.pair_combo_max_age, 9);
        assert_eq!(config.stage_combo_max_age, 21);
        assert_eq!(config.tail_combo_max_age, 120);
    }

    #[test]
    fn legacy_pair_window_keys_feed_the_shared_pair_window() {
        // `rl触发时限` / `忍具触发时限` are aliases of the one pair window now.
        let config = Config::from("# rl触发时限: 0.2s\n");
        assert_eq!(config.pair_combo_max_age, 12);

        let config = Config::from("# 忍具触发时限: 0.5s\n");
        assert_eq!(config.pair_combo_max_age, 30);

        let config = Config::from("# rl window: 0.15\n7700 Sakura rl\n");
        assert_eq!(config.pair_combo_max_age, 9);
        assert_eq!(config.pair_combo_max_age, combo_window_secs_to_frames(0.15));
    }

    #[test]
    fn test_art_queue_delay_comment() {
        use crate::config::art_queue_delay_secs_to_frames;

        let config = Config::from("# 武技排队等待: 0.5s\n7100 x ee");
        assert_eq!(config.art_queue_delay_frames, 30);

        let config = Config::from("# art queue delay: 0s\n7100 x ee");
        assert_eq!(config.art_queue_delay_frames, 0);

        assert_eq!(
            Config::default().art_queue_delay_frames,
            art_queue_delay_secs_to_frames(0.3),
        );
    }

    #[test]
    fn legacy_pair_trigger_window_alias_is_rejected_when_zero() {
        // A zero window is invalid for every combo stage; the default stays.
        let config = Config::from("# 忍具触发时限: 0s\n70500 x t");
        assert_eq!(config.pair_combo_max_age, 18);
    }

    #[test]
    fn cfg_bind_lines_are_ignored() {
        let config = Config::from(concat!(
            "7100  Ichimonji: Double          ee\n",
            "5500  Ashina Cross               r↓\n",
            "70500 Lazulite Shuriken          t-0.5s\n",
            "75300 Lazulite Sabimaru          ↑rq\n",
        ));
        assert!(config.combos.is_empty());
        assert_eq!(config.tool_on_t, None);
        assert_eq!(config.tool_on_q, None);
        assert!(config.tool_multi_lock_secs.is_empty());
    }

    #[test]
    fn unified_table_resolves_art_and_tool_sequences() {
        let mut config = Config::default();
        let rl = key(&[ArtToken::Block, ArtToken::Attack]);
        let up_t = key(&[ArtToken::Up, ArtToken::ProstheticUse]);
        let ee = key(&[ArtToken::Interact, ArtToken::Interact]);
        let up_r_t = key(&[ArtToken::Up, ArtToken::Right, ArtToken::ProstheticUse]);

        assert_eq!(config.bind(rl, Release::Art(7100)), None);
        assert_eq!(config.bind(up_t, Release::Tool(78400)), None);
        assert_eq!(config.bind(ee, Release::Art(5300)), None);
        assert_eq!(config.bind(up_r_t, Release::Tool(75300)), None);

        assert_eq!(config.resolve(rl), Some(Release::Art(7100)));
        assert_eq!(config.resolve(up_t), Some(Release::Tool(78400)));
        assert_eq!(config.resolve(ee), Some(Release::Art(5300)));
        assert_eq!(config.resolve(up_r_t), Some(Release::Tool(75300)));
        assert_eq!(config.combos.len(), 4);
    }

    #[test]
    fn key_packing_keeps_lengths_unambiguous() {
        // 1-key, 2-key and 3-key ranges never overlap.
        let one = key(&[ArtToken::ProstheticUse]);
        let two = key(&[ArtToken::Up, ArtToken::ProstheticUse]);
        let three = key(&[ArtToken::Up, ArtToken::Right, ArtToken::ProstheticUse]);
        assert!(one <= 0x000F);
        assert!((0x0010..=0x00FF).contains(&two));
        assert!((0x0100..=0x0FFF).contains(&three));
    }

    #[test]
    fn prefix_masks_cover_pending_sequences_only() {
        let mut config = Config::default();
        let rl = key(&[ArtToken::Block, ArtToken::Attack]);
        let up_r_t = key(&[ArtToken::Up, ArtToken::Right, ArtToken::ProstheticUse]);
        let bare_t = key(&[ArtToken::ProstheticUse]);

        config.bind(rl, Release::Art(7700));
        config.bind(up_r_t, Release::Tool(75300));
        config.bind(bare_t, Release::Tool(76000));

        let (prefix1, prefix2) = config.combos.prefix_masks();
        assert_ne!(prefix1 & ArtToken::Block.bit(), 0);
        assert_ne!(prefix1 & ArtToken::Up.bit(), 0);
        // A bare 1-key binding must not create a pending first key.
        assert_eq!(prefix1 & ArtToken::ProstheticUse.bit(), 0);
        let index = (ArtToken::Up.index() as usize - 1) * 13 + (ArtToken::Right.index() as usize - 1);
        assert_ne!(prefix2[index / 64] & (1u64 << (index % 64)), 0);
    }

    #[test]
    fn combo_windows_convert_between_ms_and_frames() {
        let mut config = Config::default();
        assert_eq!(ComboWindows::from_config(&config), ComboWindows::default());

        let windows = ComboWindows {
            pair_ms: 450,
            stage_ms: 200,
            tail_ms: 1500,
        };
        windows.apply_to(&mut config);
        assert_eq!(config.pair_combo_max_age, 27);
        assert_eq!(config.stage_combo_max_age, 12);
        assert_eq!(config.tail_combo_max_age, 90);
        assert_eq!(ComboWindows::from_config(&config), windows);
    }

    #[test]
    fn release_reports_its_uid() {
        assert_eq!(Release::Art(7100).uid(), 7100);
        assert_eq!(Release::Tool(78400).uid(), 78400);
    }
}
