use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result, anyhow};

use crate::binding_validation::{BindingValidationError, validate_scheme, validate_scheme_set};

use crate::{
    config::{
        ASHINA_RIGHT_SIDESTEP, ASHINA_SIDESTEP, ComboWindows, Config, MAX_COMBO_WINDOW_MS, MIN_COMBO_WINDOW_MS, Release,
        StepSide, ToolFirst, ToolTail,
    },
    input::{ArtToken, pack_tokens},
};

pub const KEYBIND_FILE: &str = "battle_instinct_keybinds.json";
const KEYBIND_VERSION: u32 = 3;

pub const COMBAT_ART_UID_MIN: u32 = 5000;
pub const COMBAT_ART_UID_MAX: u32 = 10000;
pub const PROSTHETIC_UID_MIN: u32 = 70000;
pub const PROSTHETIC_UID_MAX: u32 = 100000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KeyToken {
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
    ProstheticUse,
    ProstheticSwitch,
}

impl KeyToken {
    pub const ALL_NORMAL: [KeyToken; 11] = [
        KeyToken::Up,
        KeyToken::Right,
        KeyToken::Down,
        KeyToken::Left,
        KeyToken::Block,
        KeyToken::Attack,
        KeyToken::Interact,
        KeyToken::Grapple,
        KeyToken::Jump,
        KeyToken::Sprint,
        KeyToken::Crouch,
    ];
    pub fn label(self) -> &'static str {
        match self {
            KeyToken::Up => "移动前",
            KeyToken::Right => "移动右",
            KeyToken::Down => "移动后",
            KeyToken::Left => "移动左",
            KeyToken::Block => "防御",
            KeyToken::Attack => "攻击",
            KeyToken::Interact => "交互",
            KeyToken::Grapple => "钩锁",
            KeyToken::Jump => "跳跃",
            KeyToken::Sprint => "冲刺",
            KeyToken::Crouch => "下蹲",
            KeyToken::ProstheticUse => "忍具键",
            KeyToken::ProstheticSwitch => "忍具切换键",
        }
    }

    pub fn is_prosthetic(self) -> bool {
        matches!(self, KeyToken::ProstheticUse | KeyToken::ProstheticSwitch)
    }

    pub fn to_tool_first(self) -> Option<ToolFirst> {
        Some(match self {
            KeyToken::Up => ToolFirst::Up,
            KeyToken::Right => ToolFirst::Right,
            KeyToken::Down => ToolFirst::Down,
            KeyToken::Left => ToolFirst::Left,
            KeyToken::Block => ToolFirst::Block,
            KeyToken::Attack => ToolFirst::Attack,
            KeyToken::Interact => ToolFirst::Interact,
            KeyToken::Grapple => ToolFirst::Grapple,
            KeyToken::Jump => ToolFirst::Jump,
            KeyToken::Sprint => ToolFirst::Sprint,
            KeyToken::Crouch => ToolFirst::Crouch,
            KeyToken::ProstheticSwitch => ToolFirst::Switch,
            KeyToken::ProstheticUse => return None,
        })
    }

    pub fn to_tool_tail(self) -> Option<ToolTail> {
        Some(match self {
            KeyToken::ProstheticSwitch => ToolTail::Switch,
            KeyToken::ProstheticUse => ToolTail::Use,
            KeyToken::Block => ToolTail::Block,
            KeyToken::Attack => ToolTail::Attack,
            KeyToken::Interact => ToolTail::Interact,
            KeyToken::Grapple => ToolTail::Grapple,
            KeyToken::Jump => ToolTail::Jump,
            KeyToken::Sprint => ToolTail::Sprint,
            KeyToken::Crouch => ToolTail::Crouch,
            KeyToken::Up | KeyToken::Right | KeyToken::Down | KeyToken::Left => return None,
        })
    }

    pub fn to_combo_token(self) -> Option<ArtToken> {
        Some(match self {
            KeyToken::Up => ArtToken::Up,
            KeyToken::Right => ArtToken::Right,
            KeyToken::Down => ArtToken::Down,
            KeyToken::Left => ArtToken::Left,
            KeyToken::Block => ArtToken::Block,
            KeyToken::Attack => ArtToken::Attack,
            KeyToken::Interact => ArtToken::Interact,
            KeyToken::Grapple => ArtToken::Grapple,
            KeyToken::Jump => ArtToken::Jump,
            KeyToken::Sprint => ArtToken::Sprint,
            KeyToken::Crouch => ArtToken::Crouch,
            KeyToken::ProstheticUse => ArtToken::ProstheticUse,
            KeyToken::ProstheticSwitch => ArtToken::ProstheticSwitch,
        })
    }

    pub fn json_name(self) -> &'static str {
        match self {
            KeyToken::Up => "Up",
            KeyToken::Right => "Right",
            KeyToken::Down => "Down",
            KeyToken::Left => "Left",
            KeyToken::Block => "Block",
            KeyToken::Attack => "Attack",
            KeyToken::Interact => "Interact",
            KeyToken::Grapple => "Grapple",
            KeyToken::Jump => "Jump",
            KeyToken::Sprint => "Sprint",
            KeyToken::Crouch => "Crouch",
            KeyToken::ProstheticUse => "ProstheticUse",
            KeyToken::ProstheticSwitch => "ProstheticSwitch",
        }
    }

    pub fn from_json_name(name: &str) -> Option<KeyToken> {
        Some(match name {
            "Up" => KeyToken::Up,
            "Right" => KeyToken::Right,
            "Down" => KeyToken::Down,
            "Left" => KeyToken::Left,
            "Block" => KeyToken::Block,
            "Attack" => KeyToken::Attack,
            "Interact" => KeyToken::Interact,
            "Grapple" => KeyToken::Grapple,
            "Jump" => KeyToken::Jump,
            "Sprint" => KeyToken::Sprint,
            "Crouch" => KeyToken::Crouch,
            "ProstheticUse" => KeyToken::ProstheticUse,
            "ProstheticSwitch" => KeyToken::ProstheticSwitch,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingCategory {
    CombatArt,
    Prosthetic,
}

pub fn category_for_uid(uid: u32) -> Option<BindingCategory> {
    if (COMBAT_ART_UID_MIN..=COMBAT_ART_UID_MAX).contains(&uid) {
        Some(BindingCategory::CombatArt)
    } else if (PROSTHETIC_UID_MIN..=PROSTHETIC_UID_MAX).contains(&uid) {
        Some(BindingCategory::Prosthetic)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingSource {
    Json,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingEntry {
    pub uid: u32,
    pub keys: Vec<KeyToken>,
    pub source: BindingSource,
}

#[derive(Clone, Debug, Default)]
pub struct UiBindings {
    /// Every UID may have one or more complete trigger schemes.
    pub entries: HashMap<u32, Vec<Vec<KeyToken>>>,
    /// Optional per-UID override for the prosthetic multi-hit lock, in ms.
    pub tool_lock_ms: HashMap<u32, u32>,
    /// Global combo windows edited in-game, in ms; `None` = follow the cfg.
    pub combo_windows: Option<ComboWindows>,
    pub disabled: HashSet<u32>,
}

impl UiBindings {
    pub fn path_for_cfg(cfg_path: &Path) -> PathBuf {
        active_bind_file(cfg_path)
    }

    pub fn load(cfg_path: &Path) -> Result<UiBindings> {
        migrate_legacy_profiles(cfg_path);
        let path = Self::path_for_cfg(cfg_path);
        if !path.exists() {
            // A missing player JSON starts empty. `battle_instinct_keybinds.json2`
            // is deliberately dormant: the game never reads it. Rename it to
            // `.json` manually when you want to activate that preset.
            let ui = UiBindings::default();
            match ui.save(cfg_path) {
                Ok(()) => log::info!("keybinds: created empty {}", path.display()),
                Err(error) => log::warn!("keybinds: cannot create {}: {error:#}", path.display()),
            }
            return Ok(ui);
        }
        let text = fs::read_to_string(&path).with_context(|| format!("read keybind JSON {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("parse keybind JSON {}", path.display()))
    }

    fn parse(text: &str) -> Result<UiBindings> {
        // The file is generated by this MOD, but keep parsing tolerant of
        // whitespace and hand-editing. A repeated UID means multiple schemes:
        //   {"uid":1234,"keys":["Interact","Attack"]}
        // Older version-2 files contain exactly one object per UID and load
        // unchanged as a one-scheme list.
        let mut out = UiBindings::default();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else {
                return Err(anyhow!("unterminated binding object"));
            };
            let obj = &after[..end];
            if let (Some(uid), Some(keys)) = (parse_uid_field(obj), parse_keys_field(obj)?) {
                validate_scheme(uid, &keys).map_err(|error| anyhow!("UID {uid}: {error}"))?;
                let schemes = out.entries.entry(uid).or_default();
                if !schemes.contains(&keys) {
                    schemes.push(keys);
                }
                if let Some(ms) = parse_tool_lock_ms_field(obj) {
                    out.tool_lock_ms.insert(uid, ms);
                }
            }
            rest = &after[end + 1..];
        }
        out.disabled = parse_disabled_field(text);
        out.combo_windows = parse_combo_windows_field(text);
        out.entries.retain(|uid, _| !out.disabled.contains(uid));
        Ok(out)
    }

    pub fn upsert(&mut self, uid: u32, schemes: Vec<Vec<KeyToken>>) {
        self.entries.insert(uid, schemes);
    }

    pub fn save(&self, cfg_path: &Path) -> Result<()> {
        self.write_to(&Self::path_for_cfg(cfg_path))
    }

    /// Serialize to an explicit path (the active JSON or one profile file).
    fn write_to(&self, path: &Path) -> Result<()> {
        let mut uids: Vec<u32> = self
            .entries
            .keys()
            .copied()
            .filter(|uid| !self.disabled.contains(uid))
            .collect();
        uids.sort_unstable();

        let mut objects = Vec::new();
        for uid in uids {
            for keys in &self.entries[&uid] {
                let mut object = String::new();
                object.push_str("    {\"uid\":");
                object.push_str(&uid.to_string());
                object.push_str(",\"keys\":[");
                for (i, key) in keys.iter().enumerate() {
                    if i > 0 {
                        object.push(',');
                    }
                    object.push('"');
                    object.push_str(key.json_name());
                    object.push('"');
                }
                object.push(']');
                if let Some(ms) = self.tool_lock_ms.get(&uid) {
                    object.push_str(",\"tool_lock_ms\":");
                    object.push_str(&ms.to_string());
                }
                object.push('}');
                objects.push(object);
            }
        }

        let mut text = String::new();
        text.push_str("{\n");
        text.push_str(&format!("  \"version\": {KEYBIND_VERSION},\n"));
        if !self.disabled.is_empty() {
            let mut disabled: Vec<u32> = self.disabled.iter().copied().collect();
            disabled.sort_unstable();
            text.push_str("  \"disabled\": [");
            for (index, uid) in disabled.iter().enumerate() {
                if index > 0 {
                    text.push(',');
                }
                text.push_str(&uid.to_string());
            }
            text.push_str("],\n");
        }
        text.push_str("  \"bindings\": [\n");
        text.push_str(&objects.join(",\n"));
        if !objects.is_empty() {
            text.push('\n');
        }
        text.push_str("  ]");
        if let Some(windows) = self.combo_windows {
            text.push_str(",\n  \"combo_windows\": {\"pair_ms\":");
            text.push_str(&windows.pair_ms.to_string());
            text.push_str(",\"stage_ms\":");
            text.push_str(&windows.stage_ms.to_string());
            text.push_str(",\"tail_ms\":");
            text.push_str(&windows.tail_ms.to_string());
            text.push('}');
        }
        text.push_str("\n}\n");

        let tmp = path.with_extension("json.tmp");
        let backup = path.with_extension("json.bak");
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        fs::write(&tmp, text.as_bytes()).with_context(|| format!("write temp keybind JSON {}", tmp.display()))?;
        if path.exists() {
            let _ = fs::copy(path, &backup);
            fs::remove_file(path).with_context(|| format!("replace keybind JSON {}", path.display()))?;
        }
        fs::rename(&tmp, path).with_context(|| format!("commit keybind JSON {}", path.display()))?;
        Ok(())
    }
}

fn parse_tool_lock_ms_field(obj: &str) -> Option<u32> {
    parse_ms_field(obj, "\"tool_lock_ms\"")
}

/// Read one `"name": 123` millisecond field from a JSON object body.
fn parse_ms_field(obj: &str, name: &str) -> Option<u32> {
    let pos = obj.find(name)?;
    let after = &obj[pos + name.len()..];
    let colon = after.find(':')?;
    let digits: String = after[colon + 1..]
        .trim_start()
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

/// Global combo windows live at the top level of the keybind JSON:
/// `"combo_windows": {"pair_ms":300,"stage_ms":300,"tail_ms":1000}`.
fn parse_combo_windows_field(text: &str) -> Option<ComboWindows> {
    let pos = text.find("\"combo_windows\"")?;
    let after = &text[pos..];
    let open = after.find('{')?;
    let close = after[open..].find('}')?;
    let obj = &after[open + 1..open + close];
    let windows = ComboWindows {
        pair_ms: parse_ms_field(obj, "\"pair_ms\"")?,
        stage_ms: parse_ms_field(obj, "\"stage_ms\"")?,
        tail_ms: parse_ms_field(obj, "\"tail_ms\"")?,
    };
    if windows.pair_ms < MIN_COMBO_WINDOW_MS
        || windows.stage_ms < MIN_COMBO_WINDOW_MS
        || windows.tail_ms < MIN_COMBO_WINDOW_MS
        || windows.pair_ms > MAX_COMBO_WINDOW_MS
        || windows.stage_ms > MAX_COMBO_WINDOW_MS
        || windows.tail_ms > MAX_COMBO_WINDOW_MS
    {
        return None;
    }
    Some(windows)
}

/// Persist only the global combo windows, keeping every keybinding untouched.
pub fn save_combo_windows(cfg_path: &Path, windows: ComboWindows) -> Result<()> {
    let mut ui = UiBindings::load(cfg_path)?;
    ui.combo_windows = Some(windows);
    ui.save(cfg_path)
}

//----------------------------------------------------------------------------
//
//  Keybind profiles: one JSON per save, switched by a pointer file
//
//----------------------------------------------------------------------------

/// Points at the active profile file (a bare file name, no path).
pub const KEYBIND_POINTER_FILE: &str = "battle_instinct_keybinds.current";
/// Every profile file starts with this prefix.
const PROFILE_PREFIX: &str = "battle_instinct_keybinds";
/// Legacy one-JSON-per-profile folder, migrated on first load.
const LEGACY_PROFILE_DIR: &str = "battle_instinct_profiles";

fn bind_dir(cfg_path: &Path) -> &Path {
    cfg_path.parent().unwrap_or_else(|| Path::new("."))
}

/// File name for a profile suffix; the empty suffix is the default file.
pub fn profile_file_name(suffix: &str) -> String {
    if suffix.is_empty() {
        KEYBIND_FILE.to_string()
    } else {
        format!("{PROFILE_PREFIX}{suffix}.json")
    }
}

/// Suffix of a keybind file name (`None` when the name is not one of ours).
pub fn profile_suffix(file: &str) -> Option<&str> {
    let stem = file.strip_suffix(".json")?;
    if stem == PROFILE_PREFIX {
        Some("")
    } else {
        stem.strip_prefix(PROFILE_PREFIX)
    }
}

/// Keybind file the game currently reads (pointer-aware).
pub fn active_bind_file(cfg_path: &Path) -> PathBuf {
    let dir = bind_dir(cfg_path);
    if let Ok(text) = fs::read_to_string(dir.join(KEYBIND_POINTER_FILE)) {
        let name = text.trim();
        if profile_suffix(name).is_some() && dir.join(name).is_file() {
            return dir.join(name);
        }
    }
    dir.join(KEYBIND_FILE)
}

/// File name of the file the game currently reads.
pub fn active_bind_file_name(cfg_path: &Path) -> String {
    active_bind_file(cfg_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(KEYBIND_FILE)
        .to_string()
}

fn set_active_bind_file(cfg_path: &Path, file: &str) -> Result<()> {
    if profile_suffix(file).is_none() {
        return Err(anyhow!("无效的方案文件名：{file}"));
    }
    let dir = bind_dir(cfg_path);
    if file == KEYBIND_FILE {
        let pointer = dir.join(KEYBIND_POINTER_FILE);
        if pointer.exists() {
            fs::remove_file(&pointer).with_context(|| format!("remove {}", pointer.display()))?;
        }
        return Ok(());
    }
    if !dir.join(file).is_file() {
        return Err(anyhow!("方案文件不存在：{file}"));
    }
    fs::write(dir.join(KEYBIND_POINTER_FILE), file.as_bytes()).with_context(|| format!("write {KEYBIND_POINTER_FILE}"))
}

/// Every keybind file: default first, then numbered, then named.
pub fn list_profiles(cfg_path: &Path) -> Vec<String> {
    let dir = bind_dir(cfg_path);
    let mut files: Vec<String> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.file_type().map(|kind| kind.is_file()).unwrap_or(false))
                .filter_map(|entry| entry.file_name().to_str().map(ToOwned::to_owned))
                .filter(|name| profile_suffix(name).is_some())
                .collect()
        })
        .unwrap_or_default();
    if !files.iter().any(|name| name == KEYBIND_FILE) {
        files.push(KEYBIND_FILE.to_string());
    }
    files.sort_by_key(|name| profile_sort_key(name));
    files.dedup();
    files
}

fn profile_sort_key(name: &str) -> (u8, u32, String) {
    match profile_suffix(name).unwrap_or("") {
        "" => (0, 0, String::new()),
        suffix => match suffix.parse::<u32>() {
            Ok(number) => (1, number, String::new()),
            Err(_) => (2, 0, suffix.to_lowercase()),
        },
    }
}

/// Profile names become part of a file name, so reject separators etc.
pub fn sanitize_profile_name(raw: &str) -> Result<String> {
    let name = raw.trim();
    let invalid = name.is_empty()
        || name.chars().count() > 20
        || name.ends_with('.')
        || name.eq_ignore_ascii_case("current")
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'));
    if invalid {
        return Err(anyhow!("方案名称需为 1–20 个字符，且不能包含 \\ / : * ? \" < > |"));
    }
    Ok(name.to_string())
}

/// Create a blank profile without changing the active file; returns its file name.
pub fn create_profile(cfg_path: &Path, suffix: &str) -> Result<String> {
    let file = profile_file_name(suffix);
    let path = bind_dir(cfg_path).join(&file);
    if path.exists() {
        return Err(anyhow!("方案「{file}」已存在"));
    }
    UiBindings::default().write_to(&path)?;
    Ok(file)
}

/// Rename a profile file; the pointer follows the rename when it was active.
pub fn rename_profile(cfg_path: &Path, file: &str, suffix: &str) -> Result<String> {
    if file == KEYBIND_FILE {
        return Err(anyhow!("默认方案不能重命名"));
    }
    let dir = bind_dir(cfg_path);
    let source = dir.join(file);
    if !source.is_file() {
        return Err(anyhow!("方案不存在：{file}"));
    }
    let target_file = profile_file_name(suffix);
    if target_file == file {
        return Ok(file.to_string());
    }
    if dir.join(&target_file).exists() {
        return Err(anyhow!("方案「{target_file}」已存在"));
    }
    // Resolve the active file before the rename: afterwards the pointer would
    // fall back to the default because the old name no longer exists.
    let was_active = active_bind_file_name(cfg_path) == file;
    fs::rename(&source, dir.join(&target_file)).with_context(|| format!("rename {file}"))?;
    if was_active {
        set_active_bind_file(cfg_path, &target_file)?;
    }
    Ok(target_file)
}

/// Switch the game to another keybind file (hot reload is triggered by the caller).
pub fn apply_profile(cfg_path: &Path, file: &str) -> Result<()> {
    set_active_bind_file(cfg_path, file)
}

/// Delete a profile file; deleting the active one falls back to the default.
pub fn delete_profile(cfg_path: &Path, file: &str) -> Result<()> {
    if file == KEYBIND_FILE {
        return Err(anyhow!("默认方案不能删除"));
    }
    let was_active = active_bind_file_name(cfg_path) == file;
    let path = bind_dir(cfg_path).join(file);
    if path.exists() {
        fs::remove_file(&path).with_context(|| format!("delete {file}"))?;
    }
    if was_active {
        set_active_bind_file(cfg_path, KEYBIND_FILE)?;
    }
    Ok(())
}

/// Move `battle_instinct_profiles/*.json` into the flat naming scheme once.
fn migrate_legacy_profiles(cfg_path: &Path) {
    let dir = bind_dir(cfg_path);
    let legacy = dir.join(LEGACY_PROFILE_DIR);
    let Ok(entries) = fs::read_dir(&legacy) else {
        return;
    };
    for entry in entries.filter_map(|entry| entry.ok()) {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let mut suffix = stem.to_string();
        let mut target = dir.join(profile_file_name(&suffix));
        let mut index = 2;
        while target.exists() {
            suffix = format!("{stem}-{index}");
            target = dir.join(profile_file_name(&suffix));
            index += 1;
        }
        let _ = fs::rename(&path, &target);
    }
    let _ = fs::remove_dir(&legacy);
}

fn parse_uid_field(obj: &str) -> Option<u32> {
    let pos = obj.find("\"uid\"")?;
    let after = &obj[pos + 5..];
    let colon = after.find(':')?;
    let digits: String = after[colon + 1..]
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn parse_disabled_field(text: &str) -> HashSet<u32> {
    let Some(pos) = text.find("\"disabled\"") else {
        return HashSet::new();
    };
    let after = &text[pos + 10..];
    let Some(open) = after.find('[') else {
        return HashSet::new();
    };
    let Some(close) = after[open + 1..].find(']') else {
        return HashSet::new();
    };
    let arr = &after[open + 1..open + 1 + close];
    let mut out = HashSet::new();
    let mut digits = String::new();
    for ch in arr.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            if let Ok(uid) = digits.parse() {
                out.insert(uid);
            }
            digits.clear();
        }
    }
    if !digits.is_empty() {
        if let Ok(uid) = digits.parse() {
            out.insert(uid);
        }
    }
    out
}

fn parse_keys_field(obj: &str) -> Result<Option<Vec<KeyToken>>> {
    let Some(pos) = obj.find("\"keys\"") else {
        return Ok(None);
    };
    let after = &obj[pos + 6..];
    let Some(open) = after.find('[') else {
        return Err(anyhow!("missing keys array"));
    };
    let Some(close) = after[open + 1..].find(']') else {
        return Err(anyhow!("unterminated keys array"));
    };
    let arr = &after[open + 1..open + 1 + close];
    let mut keys = Vec::new();
    let mut rest = arr;
    while let Some(q0) = rest.find('"') {
        let after_q = &rest[q0 + 1..];
        let Some(q1) = after_q.find('"') else {
            return Err(anyhow!("unterminated key name"));
        };
        let name = &after_q[..q1];
        keys.push(KeyToken::from_json_name(name).ok_or_else(|| anyhow!("unknown key {name}"))?);
        rest = &after_q[q1 + 1..];
    }
    Ok(Some(keys))
}

#[derive(Clone, Debug, Default)]
pub struct BindingSnapshot {
    /// One entry represents one complete trigger scheme. The same UID may
    /// appear multiple times, in the order it should be shown in the editor.
    pub entries: Vec<BindingEntry>,
    pub names: HashMap<u32, String>,
    /// Effective per-UID multi-hit lock in milliseconds from JSON overrides.
    pub tool_lock_ms: HashMap<u32, u32>,
    /// UIDs whose multi-hit lock is explicitly overridden by the JSON file.
    pub tool_lock_override_ms: HashSet<u32>,
    /// Global combo windows currently in effect (milliseconds).
    pub combo_windows: ComboWindows,
    /// File name of the active keybind file.
    pub active_file: String,
    /// Every keybind file on disk, default first.
    pub profiles: Vec<String>,
}

impl BindingSnapshot {
    pub fn load(cfg_path: &Path) -> Result<BindingSnapshot> {
        let config = Config::open(cfg_path)?;
        let ui = UiBindings::load(cfg_path)?;
        Ok(Self::from_config(cfg_path, &config, &ui))
    }

    fn from_config(cfg_path: &Path, config: &Config, ui: &UiBindings) -> BindingSnapshot {
        // cfg is no longer a keybind source. The JSON file is authoritative;
        // parse_names below still reads the cfg only for display names.
        let mut entries = Vec::new();
        for (uid, schemes) in &ui.entries {
            if ui.disabled.contains(uid) {
                continue;
            }
            for keys in schemes {
                entries.push(BindingEntry {
                    uid: *uid,
                    keys: keys.clone(),
                    source: BindingSource::Json,
                });
            }
        }
        // Stable sort keeps the JSON scheme order within one UID.
        entries.sort_by_key(|entry| entry.uid);

        let mut tool_lock_ms = HashMap::new();
        for uid in ui.entries.keys().chain(ui.tool_lock_ms.keys()) {
            tool_lock_ms
                .entry(*uid)
                .or_insert_with(|| config.tool_lock_ms(Some(*uid)));
        }
        let mut tool_lock_override_ms = HashSet::new();
        for (uid, ms) in &ui.tool_lock_ms {
            tool_lock_ms.insert(*uid, *ms);
            tool_lock_override_ms.insert(*uid);
        }

        BindingSnapshot {
            entries,
            names: parse_names(cfg_path),
            tool_lock_ms,
            tool_lock_override_ms,
            combo_windows: ui.combo_windows.unwrap_or_else(|| ComboWindows::from_config(config)),
            active_file: active_bind_file_name(cfg_path),
            profiles: list_profiles(cfg_path),
        }
    }

    pub fn entries_for_uid(&self, uid: u32) -> Vec<&BindingEntry> {
        self.entries.iter().filter(|entry| entry.uid == uid).collect()
    }

    pub fn name(&self, uid: u32) -> Option<&str> {
        self.names.get(&uid).map(String::as_str)
    }

    pub fn tool_lock_ms_for(&self, uid: u32) -> u32 {
        self.tool_lock_ms
            .get(&uid)
            .copied()
            .unwrap_or((crate::config::DEFAULT_TOOL_MULTI_LOCK_SECS * 1000.0) as u32)
    }

    pub fn has_tool_lock_override(&self, uid: u32) -> bool {
        self.tool_lock_override_ms.contains(&uid)
    }

    pub fn validate_candidate(&self, uid: u32, keys: &[KeyToken]) -> Result<(), BindingValidationError> {
        crate::binding_validation::validate_candidate(&self.entries, uid, keys)
    }

    pub fn validate_scheme_set(&self, uid: u32, schemes: &[Vec<KeyToken>]) -> Result<(), BindingValidationError> {
        validate_scheme_set(&self.entries, uid, schemes)
    }

    pub fn conflicting_entries(&self, uid: u32, schemes: &[Vec<KeyToken>]) -> Vec<&BindingEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.uid != uid && schemes.iter().any(|keys| *keys == entry.keys))
            .collect()
    }
}

/// A cfg line's trailing bind token, e.g. `ee`, `r↑`, `↑rq`, `t-0.5s`.
/// Names themselves are kept intact; the cfg is a display-name source only.
fn is_motion_token(token: &str) -> bool {
    const MOTION_CHARS: &str = "↑↓←→rlefqjtscRLEFQJTSC/-.";
    !token.is_empty() && token.chars().all(|c| c.is_ascii_digit() || MOTION_CHARS.contains(c))
}

pub fn parse_names(cfg_path: &Path) -> HashMap<u32, String> {
    let Ok(text) = fs::read_to_string(cfg_path) else {
        return HashMap::new();
    };
    let mut names = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let tokens: Vec<&str> = line
            .split_whitespace()
            .take_while(|token| !token.starts_with('#'))
            .collect();
        if tokens.len() < 2 {
            continue;
        }
        let Ok(uid) = tokens[0].parse::<u32>() else {
            continue;
        };
        if category_for_uid(uid).is_none() {
            continue;
        }
        let rest = &tokens[1..];
        let last_is_motion = rest.last().is_some_and(|token| is_motion_token(token));
        let name_end = if rest.len() >= 2 && last_is_motion {
            rest.len() - 1
        } else {
            rest.len()
        };
        let name = rest[..name_end].join(" ");
        if !name.is_empty() {
            names.entry(uid).or_insert(name);
        }
    }
    names
}

static RELOAD_REQUESTED: AtomicBool = AtomicBool::new(false);

pub fn request_reload() {
    RELOAD_REQUESTED.store(true, Ordering::Release);
}

pub fn take_reload_request() -> bool {
    RELOAD_REQUESTED.swap(false, Ordering::AcqRel)
}

pub fn load_effective_config(cfg_path: &Path) -> Result<Config> {
    let text = std::fs::read_to_string(cfg_path)?;
    load_effective_config_from_text(cfg_path, &text)
}

/// Parse the cfg once and apply the persisted JSON keybinds. Startup passes the
/// same text to Emblem/Flow/PaperGuard instead of reading the file four times.
pub fn load_effective_config_from_text(cfg_path: &Path, text: &str) -> Result<Config> {
    let mut config = Config::from(text);
    let ui = UiBindings::load(cfg_path)?;
    apply_to_config(&mut config, &ui)?;
    Ok(config)
}
pub fn apply_to_config(config: &mut Config, ui: &UiBindings) -> Result<()> {
    let managed_uids: HashSet<u32> = ui.entries.keys().chain(ui.disabled.iter()).copied().collect();
    for uid in managed_uids {
        config.combos.retain(|release| release.uid() != uid);
        if config.tool_on_t == Some(uid) {
            config.tool_on_t = None;
        }
        if config.tool_on_q == Some(uid) {
            config.tool_on_q = None;
        }
    }

    for (uid, ms) in &ui.tool_lock_ms {
        config.tool_multi_lock_secs.insert(*uid, *ms as f32 / 1000.0);
    }

    // Global combo windows edited in-game win over the cfg comment defaults.
    if let Some(windows) = ui.combo_windows {
        windows.apply_to(config);
    }

    // One unified table for both categories: combat arts and prosthetics can
    // never share a key sequence, so an insert that returns another UID is a
    // real conflict (it replaces the old `seen` map).
    for (uid, schemes) in &ui.entries {
        if ui.disabled.contains(uid) {
            continue;
        }
        validate_scheme_set(&[], *uid, schemes).map_err(|error| anyhow!("UID {uid}: {error}"))?;
        let category = category_for_uid(*uid).ok_or_else(|| anyhow!("非法 UID {uid}"))?;
        for keys in schemes {
            let mut tokens = Vec::with_capacity(keys.len());
            for key in keys {
                tokens.push(key.to_combo_token().ok_or_else(|| anyhow!("非法键位 {key:?}"))?);
            }
            let packed = pack_tokens(&tokens);
            let release = match category {
                BindingCategory::CombatArt => match *uid {
                    ASHINA_SIDESTEP => Release::Sidestep(StepSide::Left),
                    ASHINA_RIGHT_SIDESTEP => Release::Sidestep(StepSide::Right),
                    _ => Release::Art(*uid),
                },
                BindingCategory::Prosthetic => Release::Tool(*uid),
            };
            if let Some(previous) = config.combos.insert(packed, release) {
                if previous.uid() != *uid {
                    return Err(anyhow!(
                        "键位冲突：UID {} 和 UID {uid} 都使用了 {keys:?}",
                        previous.uid()
                    ));
                }
            }
            // Bare `q`/`t` keep their dedicated fields: the bare-`t` tool is the
            // return-to-default target and both drive the multi-hit refresh.
            if category == BindingCategory::Prosthetic && keys.len() == 1 {
                match keys[0] {
                    KeyToken::ProstheticUse => config.tool_on_t = Some(*uid),
                    KeyToken::ProstheticSwitch => config.tool_on_q = Some(*uid),
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

/// Persist every scheme for one UID. The UID is no longer disabled.
pub fn save_ui_schemes(
    cfg_path: &Path,
    snapshot: &BindingSnapshot,
    uid: u32,
    schemes: Vec<Vec<KeyToken>>,
    tool_lock_ms: Option<u32>,
) -> Result<()> {
    snapshot
        .validate_scheme_set(uid, &schemes)
        .map_err(|error| anyhow!(error.to_string()))?;
    let mut ui = UiBindings::load(cfg_path)?;
    ui.disabled.remove(&uid);
    ui.upsert(uid, schemes);
    set_tool_lock_override(&mut ui, uid, tool_lock_ms);
    ui.save(cfg_path)
}

/// Save a complete scheme set and remove only the exact conflicting schemes
/// owned by other UIDs. All their remaining schemes are preserved in the
/// player JSON.
pub fn save_ui_schemes_overwrite(
    cfg_path: &Path,
    snapshot: &BindingSnapshot,
    uid: u32,
    schemes: Vec<Vec<KeyToken>>,
    tool_lock_ms: Option<u32>,
) -> Result<()> {
    let mut seen = HashSet::new();
    for keys in &schemes {
        validate_scheme(uid, keys).map_err(|error| anyhow!(error.to_string()))?;
        if !seen.insert(keys.clone()) {
            return Err(anyhow!(BindingValidationError::DuplicateScheme.to_string()));
        }
    }
    if schemes.is_empty() {
        return Err(anyhow!(BindingValidationError::EmptySchemeSet.to_string()));
    }

    let conflicts = snapshot.conflicting_entries(uid, &schemes);
    let mut removed_by_uid = HashMap::<u32, HashSet<Vec<KeyToken>>>::new();
    for entry in conflicts {
        removed_by_uid.entry(entry.uid).or_default().insert(entry.keys.clone());
    }

    let mut ui = UiBindings::load(cfg_path)?;
    for (conflict_uid, removed) in removed_by_uid {
        let remaining: Vec<Vec<KeyToken>> = snapshot
            .entries_for_uid(conflict_uid)
            .into_iter()
            .filter(|entry| !removed.contains(&entry.keys))
            .map(|entry| entry.keys.clone())
            .collect();
        if remaining.is_empty() {
            ui.entries.remove(&conflict_uid);
            ui.disabled.insert(conflict_uid);
        } else {
            ui.entries.insert(conflict_uid, remaining);
            ui.disabled.remove(&conflict_uid);
        }
    }

    ui.disabled.remove(&uid);
    ui.upsert(uid, schemes);
    set_tool_lock_override(&mut ui, uid, tool_lock_ms);
    ui.save(cfg_path)
}

fn set_tool_lock_override(ui: &mut UiBindings, uid: u32, tool_lock_ms: Option<u32>) {
    match tool_lock_ms {
        Some(ms) => {
            ui.tool_lock_ms.insert(uid, ms);
        }
        None => {
            ui.tool_lock_ms.remove(&uid);
        }
    }
}

/// Remove every trigger binding for `uid`. The UID stays disabled in the player
/// JSON so it cannot reappear after the reset.
pub fn reset_ui_binding(cfg_path: &Path, uid: u32) -> Result<()> {
    if category_for_uid(uid).is_none() {
        return Err(anyhow!("invalid UID {uid}"));
    }
    let mut ui = UiBindings::load(cfg_path)?;
    ui.entries.remove(&uid);
    ui.disabled.insert(uid);
    ui.save(cfg_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(prefix: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "battle-instinct-{prefix}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_name_and_key_json() {
        let text = r#"{
          "version": 1,
          "bindings": [
            {"uid":7100,"keys":["Interact","Attack"]},
            {"uid":70500,"keys":["ProstheticUse"]}
          ]
        }"#;
        let ui = UiBindings::parse(text).unwrap();
        assert_eq!(ui.entries[&7100], vec![vec![KeyToken::Interact, KeyToken::Attack]]);
        assert_eq!(ui.entries[&70500], vec![vec![KeyToken::ProstheticUse]]);
    }

    #[test]
    fn parse_groups_repeated_uid_into_schemes_in_order() {
        let text = r#"{
          "version": 3,
          "bindings": [
            {"uid":7100,"keys":["Interact","Attack"]},
            {"uid":7100,"keys":["Block","Attack"]},
            {"uid":70500,"keys":["ProstheticUse"]}
          ]
        }"#;
        let ui = UiBindings::parse(text).unwrap();
        assert_eq!(
            ui.entries[&7100],
            vec![
                vec![KeyToken::Interact, KeyToken::Attack],
                vec![KeyToken::Block, KeyToken::Attack],
            ]
        );
    }

    #[test]
    fn parse_three_key_art_json() {
        let text = r#"{
          "version": 3,
          "bindings": [
            {"uid":7700,"keys":["Block","Attack","Interact"]}
          ]
        }"#;
        let ui = UiBindings::parse(text).unwrap();
        assert_eq!(
            ui.entries[&7700],
            vec![vec![KeyToken::Block, KeyToken::Attack, KeyToken::Interact]]
        );
    }

    #[test]
    fn rejects_prosthetic_key_as_first() {
        let snap = BindingSnapshot::default();
        assert!(
            snap.validate_candidate(7100, &[KeyToken::ProstheticUse, KeyToken::Attack])
                .is_err()
        );
    }

    #[test]
    fn conflict_is_checked_across_all_bindings() {
        let snap = BindingSnapshot {
            entries: vec![BindingEntry {
                uid: 7100,
                keys: vec![KeyToken::Interact, KeyToken::Attack],
                source: BindingSource::Json,
            }],
            names: HashMap::new(),
            tool_lock_ms: HashMap::new(),
            tool_lock_override_ms: HashSet::new(),
            combo_windows: ComboWindows::default(),
            active_file: KEYBIND_FILE.to_string(),
            profiles: Vec::new(),
        };
        let error = snap
            .validate_candidate(5200, &[KeyToken::Interact, KeyToken::Attack])
            .unwrap_err();
        assert_eq!(error.to_string(), "当前键位已被占用");
    }

    #[test]
    fn combo_windows_roundtrip_and_apply_to_config() {
        let dir = temp_dir("combo-windows");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "").unwrap();

        let windows = ComboWindows {
            pair_ms: 450,
            stage_ms: 200,
            tail_ms: 1500,
        };
        save_combo_windows(&cfg, windows).unwrap();

        let ui = UiBindings::load(&cfg).unwrap();
        assert_eq!(ui.combo_windows, Some(windows));

        let mut config = Config::default();
        apply_to_config(&mut config, &ui).unwrap();
        assert_eq!(config.pair_combo_max_age, 27);
        assert_eq!(config.stage_combo_max_age, 12);
        assert_eq!(config.tail_combo_max_age, 90);

        // The editor reads the same effective values back.
        let snapshot = BindingSnapshot::load(&cfg).unwrap();
        assert_eq!(snapshot.combo_windows, windows);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_combo_windows_in_json_fall_back_to_the_cfg() {
        let dir = temp_dir("combo-windows-invalid");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "# 连招双键时限: 0.4s\n").unwrap();
        std::fs::write(
            UiBindings::path_for_cfg(&cfg),
            r#"{"version":3,"bindings":[],"combo_windows":{"pair_ms":0,"stage_ms":300,"tail_ms":1000}}"#,
        )
        .unwrap();

        let ui = UiBindings::load(&cfg).unwrap();
        assert_eq!(ui.combo_windows, None);
        let mut config = Config::open(&cfg).unwrap();
        apply_to_config(&mut config, &ui).unwrap();
        assert_eq!(config.pair_combo_max_age, 24);

        let snapshot = BindingSnapshot::load(&cfg).unwrap();
        assert_eq!(snapshot.combo_windows.pair_ms, 400);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn profiles_switch_by_pointer_and_ignore_backup_files() {
        let dir = temp_dir("profiles");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "").unwrap();

        // The default file is always listed, even before it exists.
        assert_eq!(active_bind_file_name(&cfg), KEYBIND_FILE);
        assert_eq!(list_profiles(&cfg), vec![KEYBIND_FILE.to_string()]);

        let mut ui = UiBindings::default();
        ui.entries
            .insert(7100, vec![vec![KeyToken::Interact, KeyToken::Interact]]);
        ui.save(&cfg).unwrap();

        // New save = blank profile; it does not switch the active file.
        let first = create_profile(&cfg, "1").unwrap();
        assert_eq!(first, "battle_instinct_keybinds1.json");
        assert!(dir.join(&first).is_file());
        assert_eq!(active_bind_file_name(&cfg), KEYBIND_FILE);

        // Change the bindings, save another profile, then switch to it.
        let mut changed = UiBindings::load(&cfg).unwrap();
        changed.entries.insert(7100, vec![vec![KeyToken::Up, KeyToken::Attack]]);
        changed.save(&cfg).unwrap();
        let second = create_profile(&cfg, "2").unwrap();
        apply_profile(&cfg, &second).unwrap();
        assert_eq!(active_bind_file_name(&cfg), second);

        // Edits after the switch land in the active profile file only.
        let mut active = UiBindings::load(&cfg).unwrap();
        assert!(active.entries.is_empty());
        active
            .entries
            .insert(7100, vec![vec![KeyToken::Jump, KeyToken::Crouch]]);
        active.save(&cfg).unwrap();
        let second_text = std::fs::read_to_string(dir.join(&second)).unwrap();
        let second_saved = UiBindings::parse(&second_text).unwrap();
        assert_eq!(
            second_saved.entries[&7100],
            vec![vec![KeyToken::Jump, KeyToken::Crouch]]
        );
        let first_text = std::fs::read_to_string(dir.join(&first)).unwrap();
        let first_saved = UiBindings::parse(&first_text).unwrap();
        assert!(first_saved.entries.is_empty());
        assert!(first_saved.combo_windows.is_none());
        assert!(first_saved.tool_lock_ms.is_empty());
        assert!(first_saved.disabled.is_empty());

        // Backups and other JSONs never show up as profiles.
        std::fs::write(dir.join("battle_instinct_keybinds1.json.bak"), "{}").unwrap();
        std::fs::write(dir.join("unrelated.json"), "{}").unwrap();
        let listed = list_profiles(&cfg);
        assert!(listed.contains(&KEYBIND_FILE.to_string()));
        assert!(listed.contains(&first));
        assert!(listed.contains(&second));
        assert!(!listed.iter().any(|name| name.ends_with(".bak")));
        assert_eq!(listed.len(), 3);

        // Rename follows the pointer, delete falls back to the default.
        let renamed = rename_profile(&cfg, &second, "主号").unwrap();
        assert_eq!(renamed, "battle_instinct_keybinds主号.json");
        assert_eq!(active_bind_file_name(&cfg), renamed);
        assert!(!dir.join(&second).exists());
        delete_profile(&cfg, &renamed).unwrap();
        assert!(!dir.join(&renamed).exists());
        assert_eq!(active_bind_file_name(&cfg), KEYBIND_FILE);
        assert!(UiBindings::load(&cfg).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn legacy_profile_folder_is_migrated_on_load() {
        let dir = temp_dir("profiles-legacy");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "").unwrap();
        let legacy = dir.join("battle_instinct_profiles");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("主号.json"), r#"{"version":3,"bindings":[]}"#).unwrap();
        std::fs::write(legacy.join("主号.json.bak"), "{}").unwrap();

        UiBindings::load(&cfg).unwrap();

        assert!(dir.join("battle_instinct_keybinds主号.json").is_file());
        assert!(!dir.join("battle_instinct_keybinds主号.json.bak").is_file());
        // Non-JSON leftovers stay behind; only the profile itself moves.
        assert!(legacy.join("主号.json.bak").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn profile_file_names_and_validation() {
        assert_eq!(profile_suffix("battle_instinct_keybinds.json"), Some(""));
        assert_eq!(profile_suffix("battle_instinct_keybinds2.json"), Some("2"));
        assert_eq!(profile_suffix("battle_instinct_keybinds主号.json"), Some("主号"));
        assert_eq!(profile_suffix("battle_instinct_keybinds.json.bak"), None);
        assert_eq!(profile_suffix("unrelated.json"), None);
        assert_eq!(profile_file_name(""), "battle_instinct_keybinds.json");
        assert_eq!(profile_file_name("3"), "battle_instinct_keybinds3.json");

        assert!(sanitize_profile_name("   ").is_err());
        assert!(sanitize_profile_name("a/b").is_err());
        assert!(sanitize_profile_name("a:b").is_err());
        assert!(sanitize_profile_name("current").is_err());
        assert!(sanitize_profile_name("x".repeat(21).as_str()).is_err());
        assert_eq!(sanitize_profile_name(" 主号 build ").unwrap(), "主号 build");
    }

    #[test]
    fn json_save_roundtrip_preserves_all_schemes_and_order() {
        let dir = temp_dir("bindings");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "7100 Ichimonji: Double\n70500 Lazulite Shuriken\n").unwrap();
        let snapshot = BindingSnapshot::load(&cfg).unwrap();
        let schemes = vec![
            vec![KeyToken::Interact, KeyToken::Attack],
            vec![KeyToken::Block, KeyToken::Attack],
        ];
        save_ui_schemes(&cfg, &snapshot, 7100, schemes.clone(), None).unwrap();

        let ui = UiBindings::load(&cfg).unwrap();
        assert_eq!(ui.entries[&7100], schemes);
        assert_eq!(ui.entries.get(&70500), None);

        let text = std::fs::read_to_string(UiBindings::path_for_cfg(&cfg)).unwrap();
        assert!(text.contains("\"version\": 3"));
        assert_eq!(text.matches("\"uid\":7100").count(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parse_names_keeps_multiword_names_and_drops_motion_tokens() {
        let dir = temp_dir("names");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(
            &cfg,
            "7100 Ichimonji: Double ee\n5500 Ashina Cross\n70500 Lazulite Shuriken t-0.5s\n",
        )
        .unwrap();
        let names = parse_names(&cfg);
        assert_eq!(names.get(&7100).map(String::as_str), Some("Ichimonji: Double"));
        assert_eq!(names.get(&5500).map(String::as_str), Some("Ashina Cross"));
        assert_eq!(names.get(&70500).map(String::as_str), Some("Lazulite Shuriken"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn shipped_cfg_names_survive_the_cfg_bind_disable() {
        let en = parse_names(Path::new("res/battle_instinct.cfg"));
        assert_eq!(en.get(&7100).map(String::as_str), Some("Ichimonji: Double"));
        assert_eq!(en.get(&5500).map(String::as_str), Some("Ashina Cross"));
        let zh = parse_names(Path::new("res/battle_instinct_zh.cfg"));
        assert_eq!(zh.get(&7100).map(String::as_str), Some("一字斩·二连"));
        assert_eq!(zh.get(&5500).map(String::as_str), Some("绝技·苇名十字斩"));
    }

    #[test]
    fn dormant_json2_is_ignored_and_missing_json_starts_empty() {
        let dir = temp_dir("dormant-json2");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "7100 Ichimonji\n5200 Nightjar\n").unwrap();
        let dormant = dir.join("battle_instinct_keybinds.json2");
        std::fs::write(
            &dormant,
            r#"{"version":3,"bindings":[{"uid":7100,"keys":["Interact","Attack"]}]}"#,
        )
        .unwrap();

        let ui = UiBindings::load(&cfg).unwrap();
        assert!(ui.entries.is_empty(), ".json2 must never be loaded automatically");
        let json = UiBindings::path_for_cfg(&cfg);
        assert!(json.is_file(), "a missing player JSON should still be created empty");
        assert!(!std::fs::read_to_string(&json).unwrap().contains("\"uid\""));

        // Once the player JSON exists, it is the only source; `.json2` stays dormant.
        std::fs::write(
            &json,
            r#"{"version":3,"bindings":[{"uid":5200,"keys":["Block","Attack"]}]}"#,
        )
        .unwrap();
        let second = UiBindings::load(&cfg).unwrap();
        assert!(second.entries.contains_key(&5200));
        assert!(!second.entries.contains_key(&7100));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn existing_json_is_reused_unchanged() {
        let dir = temp_dir("reuse-json");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "7100 Ichimonji\n5200 Nightjar\n").unwrap();
        std::fs::write(
            UiBindings::path_for_cfg(&cfg),
            r#"{"version":3,"bindings":[{"uid":7100,"keys":["Jump","Crouch"]}]}"#,
        )
        .unwrap();
        let ui = UiBindings::load(&cfg).unwrap();
        assert_eq!(ui.entries[&7100], vec![vec![KeyToken::Jump, KeyToken::Crouch]]);
        assert!(!ui.entries.contains_key(&5200));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn disabled_uids_are_parsed_and_excluded_from_snapshot() {
        let config = Config::default();
        let ui = UiBindings::parse(
            r#"{
              "version": 2,
              "disabled": [7100],
              "bindings": [
                {"uid":5200,"keys":["Interact","Attack"]}
              ]
            }"#,
        )
        .unwrap();
        assert!(ui.disabled.contains(&7100));
        let snapshot = BindingSnapshot::from_config(Path::new("__missing_cfg__"), &config, &ui);
        assert!(snapshot.entries_for_uid(7100).is_empty());
        assert_eq!(snapshot.entries_for_uid(5200)[0].source, BindingSource::Json);
    }

    #[test]
    fn overwrite_removes_only_conflicting_scheme_and_keeps_other_schemes() {
        let dir = temp_dir("overwrite");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "7100 Ichimonji\n5200 Nightjar\n").unwrap();
        std::fs::write(
            UiBindings::path_for_cfg(&cfg),
            r#"{
              "version": 3,
              "bindings": [
                {"uid":7100,"keys":["Interact","Interact"]},
                {"uid":7100,"keys":["Up","Attack"]},
                {"uid":5200,"keys":["Block","Attack"]}
              ]
            }"#,
        )
        .unwrap();
        let snapshot = BindingSnapshot::load(&cfg).unwrap();
        assert_eq!(snapshot.entries_for_uid(7100).len(), 2);

        save_ui_schemes_overwrite(
            &cfg,
            &snapshot,
            5200,
            vec![vec![KeyToken::Interact, KeyToken::Interact]],
            None,
        )
        .unwrap();

        let ui = UiBindings::load(&cfg).unwrap();
        assert_eq!(ui.entries[&7100], vec![vec![KeyToken::Up, KeyToken::Attack]]);
        assert!(!ui.disabled.contains(&7100));
        assert_eq!(ui.entries[&5200], vec![vec![KeyToken::Interact, KeyToken::Interact]]);

        let mut effective = Config::open(&cfg).unwrap();
        apply_to_config(&mut effective, &ui).unwrap();
        assert_eq!(
            effective.resolve(pack_tokens(&[ArtToken::Interact, ArtToken::Interact])),
            Some(Release::Art(5200))
        );
        assert_eq!(
            effective.resolve(pack_tokens(&[ArtToken::Up, ArtToken::Attack])),
            Some(Release::Art(7100))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cfg_bind_lines_do_not_apply_when_json_exists() {
        let dir = temp_dir("cfg-disabled");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "7100 Ichimonji: Double  ee\n70500 Lazulite Shuriken  t\n").unwrap();
        std::fs::write(
            UiBindings::path_for_cfg(&cfg),
            r#"{"version":3,"bindings":[{"uid":5200,"keys":["Interact","Attack"]}]}"#,
        )
        .unwrap();

        let config = load_effective_config(&cfg).unwrap();
        assert_eq!(
            config.resolve(pack_tokens(&[ArtToken::Interact, ArtToken::Attack])),
            Some(Release::Art(5200))
        );
        assert!(
            config
                .resolve(pack_tokens(&[ArtToken::Interact, ArtToken::Interact]))
                .is_none()
        );
        assert_eq!(config.tool_on_t, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn json_bindings_apply_to_config() {
        let mut config = Config::default();
        let mut ui = UiBindings::default();
        ui.entries
            .insert(7100, vec![vec![KeyToken::Interact, KeyToken::Attack]]);
        ui.entries.insert(70500, vec![vec![KeyToken::ProstheticSwitch]]);
        apply_to_config(&mut config, &ui).unwrap();
        assert_eq!(
            config.resolve(pack_tokens(&[ArtToken::Interact, ArtToken::Attack])),
            Some(Release::Art(7100))
        );
        assert_eq!(config.tool_on_q, Some(70500));
    }

    #[test]
    fn three_key_art_scheme_applies_and_roundtrips_through_snapshot() {
        let mut config = Config::default();
        let mut ui = UiBindings::default();
        ui.entries
            .insert(7700, vec![vec![KeyToken::Block, KeyToken::Attack, KeyToken::Interact]]);
        apply_to_config(&mut config, &ui).unwrap();
        assert_eq!(
            config.resolve(pack_tokens(&[ArtToken::Block, ArtToken::Attack, ArtToken::Interact,])),
            Some(Release::Art(7700))
        );

        let snapshot = BindingSnapshot::from_config(Path::new("__missing_cfg__"), &config, &ui);
        assert_eq!(
            snapshot.entries_for_uid(7700)[0].keys,
            vec![KeyToken::Block, KeyToken::Attack, KeyToken::Interact]
        );
    }

    #[test]
    fn multiple_art_schemes_are_applied_for_same_uid() {
        let mut config = Config::default();
        let mut ui = UiBindings::default();
        ui.entries.insert(
            7100,
            vec![
                vec![KeyToken::Jump, KeyToken::Crouch],
                vec![KeyToken::Block, KeyToken::Attack],
            ],
        );
        apply_to_config(&mut config, &ui).unwrap();
        assert_eq!(
            config.resolve(pack_tokens(&[ArtToken::Jump, ArtToken::Crouch])),
            Some(Release::Art(7100))
        );
        assert_eq!(
            config.resolve(pack_tokens(&[ArtToken::Block, ArtToken::Attack])),
            Some(Release::Art(7100))
        );
    }

    #[test]
    fn three_key_prosthetic_scheme_applies_and_roundtrips_through_snapshot() {
        let mut config = Config::default();
        let mut ui = UiBindings::default();
        ui.entries.insert(
            75300,
            vec![vec![KeyToken::Up, KeyToken::Block, KeyToken::ProstheticSwitch]],
        );
        apply_to_config(&mut config, &ui).unwrap();
        assert_eq!(
            config.resolve(pack_tokens(&[
                ArtToken::Up,
                ArtToken::Block,
                ArtToken::ProstheticSwitch,
            ])),
            Some(Release::Tool(75300))
        );

        let snapshot = BindingSnapshot::from_config(Path::new("__missing_cfg__"), &config, &ui);
        assert_eq!(
            snapshot.entries_for_uid(75300)[0].keys,
            vec![KeyToken::Up, KeyToken::Block, KeyToken::ProstheticSwitch]
        );
    }

    #[test]
    fn multiple_prosthetic_schemes_are_applied_for_same_uid() {
        let mut config = Config::default();
        let mut ui = UiBindings::default();
        ui.entries.insert(
            70500,
            vec![
                vec![KeyToken::ProstheticUse],
                vec![KeyToken::Up, KeyToken::ProstheticUse],
            ],
        );
        apply_to_config(&mut config, &ui).unwrap();
        assert_eq!(config.tool_on_t, Some(70500));
        assert_eq!(
            config.resolve(pack_tokens(&[ArtToken::Up, ArtToken::ProstheticUse])),
            Some(Release::Tool(70500))
        );
    }

    #[test]
    fn parses_and_applies_jump_sprint_crouch_tokens() {
        let ui = UiBindings::parse(
            r#"{
              "version": 2,
              "bindings": [
                {"uid":5100,"keys":["Jump","Crouch"]},
                {"uid":70500,"keys":["Sprint","ProstheticUse"]}
              ]
            }"#,
        )
        .unwrap();
        assert_eq!(
            ui.entries.get(&5100),
            Some(&vec![vec![KeyToken::Jump, KeyToken::Crouch]])
        );
        assert_eq!(
            ui.entries.get(&70500),
            Some(&vec![vec![KeyToken::Sprint, KeyToken::ProstheticUse]])
        );

        let mut config = Config::default();
        apply_to_config(&mut config, &ui).unwrap();
        assert_eq!(
            config.resolve(pack_tokens(&[ArtToken::Jump, ArtToken::Crouch])),
            Some(Release::Art(5100))
        );
        assert_eq!(
            config.resolve(pack_tokens(&[ArtToken::Sprint, ArtToken::ProstheticUse])),
            Some(Release::Tool(70500))
        );
    }

    /// The shipped keybind preset must survive the unified table: every scheme
    /// resolves back to the UID that declared it. This is the real-world guard
    /// for 3-key prosthetic/art schemes and the bare `q`/`t` bindings.
    #[test]
    fn bundled_preset_loads_through_the_unified_table() {
        let ui = UiBindings::parse(include_str!("../dist/zh/battle_instinct_keybinds.json2")).unwrap();
        let mut config = Config::default();
        apply_to_config(&mut config, &ui).unwrap();
        assert!(config.combos.len() > 20);

        for (uid, schemes) in &ui.entries {
            for keys in schemes {
                let tokens: Vec<ArtToken> = keys.iter().map(|key| key.to_combo_token().unwrap()).collect();
                let resolved = config
                    .resolve(pack_tokens(&tokens))
                    .expect("preset scheme must be bound");
                assert_eq!(resolved.uid(), *uid, "scheme {keys:?} resolved to the wrong UID");
            }
        }
        assert_eq!(config.tool_on_t, Some(70500));
        assert_eq!(config.tool_on_q, Some(74100));
    }

    #[test]
    fn parses_tool_lock_ms_from_multiple_binding_objects() {
        let ui = UiBindings::parse(
            r#"{
              "version": 3,
              "bindings": [
                {"uid":71200,"keys":["Crouch","ProstheticUse"],"tool_lock_ms":850},
                {"uid":71300,"keys":["Jump","ProstheticUse"]}
              ]
            }"#,
        )
        .unwrap();
        assert_eq!(ui.tool_lock_ms.get(&71200), Some(&850));
        assert_eq!(ui.tool_lock_ms.get(&71300), None);
    }

    #[test]
    fn tool_lock_override_roundtrips_and_defaults_to_one_second() {
        let dir = temp_dir("tool-lock");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "71200 Long Spark\n").unwrap();

        let snapshot = BindingSnapshot::load(&cfg).unwrap();
        assert_eq!(snapshot.tool_lock_ms_for(71200), 1000);
        assert!(!snapshot.has_tool_lock_override(71200));

        save_ui_schemes(
            &cfg,
            &snapshot,
            71200,
            vec![vec![KeyToken::Crouch, KeyToken::ProstheticUse]],
            Some(850),
        )
        .unwrap();

        let ui = UiBindings::load(&cfg).unwrap();
        assert_eq!(ui.tool_lock_ms.get(&71200), Some(&850));
        let reloaded = BindingSnapshot::load(&cfg).unwrap();
        assert_eq!(reloaded.tool_lock_ms_for(71200), 850);
        assert!(reloaded.has_tool_lock_override(71200));

        let mut effective = Config::open(&cfg).unwrap();
        apply_to_config(&mut effective, &ui).unwrap();
        assert_eq!(effective.tool_lock_ms(Some(71200)), 850);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reset_disables_json_binding_for_uid() {
        let dir = temp_dir("reset");
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "7100 Ichimonji\n5200 Nightjar\n").unwrap();
        std::fs::write(
            UiBindings::path_for_cfg(&cfg),
            r#"{
              "version": 3,
              "bindings": [
                {"uid":7100,"keys":["Interact","Interact"]},
                {"uid":5200,"keys":["Block","Attack"]}
              ]
            }"#,
        )
        .unwrap();
        let snapshot = BindingSnapshot::load(&cfg).unwrap();
        save_ui_schemes(
            &cfg,
            &snapshot,
            7100,
            vec![vec![KeyToken::Jump, KeyToken::Crouch]],
            None,
        )
        .unwrap();
        reset_ui_binding(&cfg, 7100).unwrap();

        let ui = UiBindings::load(&cfg).unwrap();
        assert!(ui.disabled.contains(&7100));
        assert!(!ui.entries.contains_key(&7100));
        let reloaded = BindingSnapshot::load(&cfg).unwrap();
        assert!(reloaded.entries_for_uid(7100).is_empty());

        let mut effective = Config::open(&cfg).unwrap();
        apply_to_config(&mut effective, &ui).unwrap();
        assert!(!effective.combos.values().any(|release| release.uid() == 7100));
        let _ = std::fs::remove_dir_all(dir);
    }
}
