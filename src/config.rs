use std::{collections::HashMap, fs, io, path::Path};

use crate::{
    frame::Frames,
    game::UID,
    input::{ArtCombo, ComboKey, ComboTable},
};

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

impl ToolFirst {}

/// First key (dir / r / l / e / f / q) + tail (`q` / `t`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ToolCombo {
    pub first: ToolFirst,
    pub tail: ToolTail,
}

/// Three-key prosthetic sequence: first → middle → tail.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ToolCombo3 {
    pub first: ToolFirst,
    pub middle: ToolFirst,
    pub tail: ToolTail,
}

impl ToolFirst {
    #[inline(always)]
    pub const fn index(self) -> u8 {
        match self {
            ToolFirst::Up => 1,
            ToolFirst::Right => 2,
            ToolFirst::Down => 3,
            ToolFirst::Left => 4,
            ToolFirst::Block => 5,
            ToolFirst::Attack => 6,
            ToolFirst::Interact => 7,
            ToolFirst::Grapple => 8,
            ToolFirst::Jump => 9,
            ToolFirst::Sprint => 10,
            ToolFirst::Crouch => 11,
            ToolFirst::Switch => 12,
        }
    }
}

impl ToolTail {
    #[inline(always)]
    pub const fn index(self) -> u8 {
        match self {
            ToolTail::Switch => 1,
            ToolTail::Use => 2,
            ToolTail::Block => 3,
            ToolTail::Attack => 4,
            ToolTail::Interact => 5,
            ToolTail::Grapple => 6,
            ToolTail::Jump => 7,
            ToolTail::Sprint => 8,
            ToolTail::Crouch => 9,
        }
    }
}

impl ComboKey for ToolCombo {
    fn index(self) -> usize {
        ((self.first.index() as usize) << 4) | self.tail.index() as usize
    }
}

impl ComboKey for ToolCombo3 {
    fn index(self) -> usize {
        ((self.first.index() as usize) << 8) | ((self.middle.index() as usize) << 4) | self.tail.index() as usize
    }
}

/// Default `rl` (Block→Attack) combo window in seconds @60fps.
pub const DEFAULT_RL_WINDOW_SECS: f32 = 0.3;
/// Default two-key prosthetic window (first → q/t) in seconds @60fps (~18 frames).
pub const DEFAULT_TOOL_TRIGGER_WINDOW_SECS: f32 = 0.3;
/// After releasing the last art key, wait this long before flushing a queued art (@60fps).
pub const DEFAULT_ART_QUEUE_DELAY_SECS: f32 = 0.3;
const RL_WINDOW_FPS: f32 = 60.0;

/// Convert cfg seconds to frame budget (same 60fps basis as other combo windows).
pub fn rl_window_secs_to_frames(secs: f32) -> u16 {
    (secs * RL_WINDOW_FPS).round().clamp(1.0, 120.0) as u16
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

#[derive(Clone, Debug)]
pub struct Config {
    /// Combat arts keyed by two- or three-token r/l/e/f + direction combos
    /// (or empty for ∅).
    pub arts: ComboTable<ArtCombo, UID>,
    /// Two-key prosthetic binds: (↑↓←→|r|l|e|f|q) then a tail key.
    pub tools: ComboTable<ToolCombo, UID>,
    /// Three-key prosthetic binds: first → middle → tail. First → middle
    /// uses the configured 0.3s window; middle → tail allows 1s. All upstream
    /// keys must stay held when the tail is pressed.
    pub tools3: ComboTable<ToolCombo3, UID>,
    /// Unique bare-`t` prosthetic (default after other tools are released).
    pub tool_on_t: Option<UID>,
    /// Unique bare-`q` prosthetic (same fire style as bare `t`; does not become return-default).
    pub tool_on_q: Option<UID>,
    /// `rl` only: max frames after `r` edge to press `l` while still holding `r` (@60fps).
    pub rl_combo_max_age: u16,
    /// Two-key prosthetic: max frames between first key and q/t (@60fps).
    pub tool_combo_max_age: u16,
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

    pub fn art(&self, combo: ArtCombo) -> Option<UID> {
        self.arts.get(&combo).copied()
    }

    pub fn tool(&self, combo: ToolCombo) -> Option<UID> {
        self.tools.get(&combo).copied()
    }

    pub fn tool3(&self, combo: ToolCombo3) -> Option<UID> {
        self.tools3.get(&combo).copied()
    }

    /// The cfg fields below are stored as 60 fps frame budgets. These
    /// accessors return them as `Frames` so callers scale them to the measured
    /// game framerate instead of hard-coding 60 fps behaviour.
    pub fn rl_window(&self) -> Frames {
        Frames::standard(self.rl_combo_max_age)
    }

    pub fn tool_window(&self) -> Frames {
        Frames::standard(self.tool_combo_max_age)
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
            arts: ComboTable::new(),
            tools: ComboTable::new(),
            tools3: ComboTable::new(),
            tool_on_t: None,
            tool_on_q: None,
            rl_combo_max_age: rl_window_secs_to_frames(DEFAULT_RL_WINDOW_SECS),
            tool_combo_max_age: rl_window_secs_to_frames(DEFAULT_TOOL_TRIGGER_WINDOW_SECS),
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
            if let Some(secs) = parse_rl_window_comment(line) {
                config.rl_combo_max_age = rl_window_secs_to_frames(secs);
                continue;
            }
            if let Some(secs) = parse_tool_trigger_window_comment(line) {
                config.tool_combo_max_age = rl_window_secs_to_frames(secs);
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

/// `# rl触发时限: 0.1s` or `# rl window: 0.1s` (optional trailing `s`).
fn parse_rl_window_comment(line: &str) -> Option<f32> {
    parse_window_secs_comment(line, &["rl触发时限", "rl window"], false)
}

/// `# 忍具触发时限: 0.3s` or `# tool trigger window: 0.3s` (optional trailing `s`).
fn parse_tool_trigger_window_comment(line: &str) -> Option<f32> {
    parse_window_secs_comment(line, &["忍具触发时限", "tool trigger window"], false)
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
    use crate::config::{Config, rl_window_secs_to_frames};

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
    fn test_rl_window_comment() {
        let config = Config::from("# rl触发时限: 0.2s\n7100  x  ee");
        assert_eq!(config.rl_combo_max_age, 12);

        let config = Config::from("# rl window: 0.15\n7700 Sakura rl");
        assert_eq!(config.rl_combo_max_age, 9);
        assert_eq!(config.rl_combo_max_age, rl_window_secs_to_frames(0.15));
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
    fn test_tool_trigger_window_comment() {
        let config = Config::from("# 忍具触发时限: 0.5s\n70500 x t");
        assert_eq!(config.tool_combo_max_age, 30);

        let config = Config::from("# tool trigger window: 0.25\n70500 x t");
        assert_eq!(config.tool_combo_max_age, 15);
        assert_eq!(Config::default().tool_combo_max_age, 18);
    }

    #[test]
    fn cfg_bind_lines_are_ignored() {
        let config = Config::from(concat!(
            "7100  Ichimonji: Double          ee\n",
            "5500  Ashina Cross               r↓\n",
            "70500 Lazulite Shuriken          t-0.5s\n",
            "75300 Lazulite Sabimaru          ↑rq\n",
        ));
        assert!(config.arts.is_empty());
        assert!(config.tools.is_empty());
        assert!(config.tools3.is_empty());
        assert_eq!(config.tool_on_t, None);
        assert_eq!(config.tool_on_q, None);
        assert!(config.tool_multi_lock_secs.is_empty());
    }
}
