//! The pause menu owns rendering and F/controller navigation. Resolve GFx
//! objects only during its dialog update, never in WndProc or the poller.
use super::{
    ClickAction, Editor, UiState,
    i18n::{self, pick},
};
use crate::{
    bindings::KeyToken,
    game_menu, hook_util, menu_probe,
    skill_layout::{Action, PANELS, Panel, fields},
};
use anyhow::{Context, Result, ensure};
use std::{
    ffi::{CString, c_void},
    mem,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT, WPARAM},
    UI::WindowsAndMessaging::{GetClientRect, WM_CHAR, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE},
};

// MainMenuDialog updates all three item detail owners via vtable slot 2.
const UPDATE: usize = 0x140ce6be0;
const SELECT_PAGE: usize = 0x140dbc800;
const LOOKUP: usize = 0x140c66510;
// Lookup constructs this concrete reference at 0x140c669bb. Both
// accessors return &reference.value (+0x28) on the supported build.
const REF_VTABLE: usize = 0x142aa7088;
const ACCESSORS: [usize; 2] = [0x140c66fe0, 0x140c66fd0];
const VISIBLE: usize = 0x140c548c0;
const TEXT: usize = 0x140c66230;
const DROP_VALUE: usize = 0x141105670;
type Update = unsafe extern "system" fn(usize, f32, usize) -> usize;
const PICKER_UPDATE: usize = 0x140ce6940;
static PICKER_ORIGINAL: OnceLock<Update> = OnceLock::new();
pub fn picker_open() -> bool {
    game_menu::picker_dialog().is_some()
}
static ORIGINAL: OnceLock<Update> = OnceLock::new();
static FAILED: AtomicBool = AtomicBool::new(false);
static SESSION: Mutex<Option<Session>> = Mutex::new(None);
pub fn enabled() -> bool {
    ORIGINAL.get().is_some() && !FAILED.load(Ordering::Acquire)
}
pub fn install() -> Result<()> {
    for (address, signature) in [
        (
            UPDATE,
            &[0x48, 0x8b, 0xc4, 0x55, 0x56, 0x57, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d],
        ),
        (
            SELECT_PAGE,
            &[0x4c, 0x8b, 0xdc, 0x55, 0x56, 0x57, 0x48, 0x81, 0xec, 0xc0, 0, 0],
        ),
        (
            LOOKUP,
            &[0x4c, 0x89, 0x44, 0x24, 0x18, 0x4c, 0x89, 0x4c, 0x24, 0x20, 0x55, 0x53],
        ),
        (
            VISIBLE,
            &[0x40, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x01, 0x0f, 0xb6, 0xda],
        ),
        (
            TEXT,
            &[0x40, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x09, 0x48, 0x8b, 0xda],
        ),
        (
            DROP_VALUE,
            &[0x48, 0x89, 0x4c, 0x24, 0x08, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0xc7],
        ),
    ] {
        ensure!(
            menu_probe::range_executable(address, 12) && menu_probe::has_expected_prefix(address, signature),
            "unexpected GFx function at {address:x}"
        );
    }
    ensure!(
        menu_probe::has_expected_prefix(REF_VTABLE, &ACCESSORS[0].to_le_bytes())
            && menu_probe::has_expected_prefix(REF_VTABLE + 8, &ACCESSORS[1].to_le_bytes())
            && ACCESSORS.iter().all(|&a| menu_probe::range_executable(a, 5)
                && menu_probe::has_expected_prefix(a, &[0x48, 0x8d, 0x41, 0x28, 0xc3])),
        "unsupported GFx reference accessors"
    );
    if crate::skill_page::picker_active() {
        ensure!(
            menu_probe::has_expected_prefix(
                PICKER_UPDATE,
                &[
                    0x48, 0x8b, 0xc4, 0x55, 0x57, 0x41, 0x56, 0x48, 0x8d, 0xa8, 0x38, 0xf8, 0xff, 0xff
                ]
            ),
            "unexpected equipment picker"
        );
        let ptr = hook_util::create_hook_with_retry(
            PICKER_UPDATE as *mut c_void,
            picker_tick as *mut c_void,
            "equipment picker",
            false,
        )?;
        PICKER_ORIGINAL
            .set(unsafe { mem::transmute::<*mut c_void, Update>(ptr) })
            .ok()
            .context("duplicate picker hook")?;
    }
    let orig =
        hook_util::create_hook_with_retry(UPDATE as *mut c_void, tick as *mut c_void, "skill-page update", false)?;
    ORIGINAL
        .set(unsafe { mem::transmute::<*mut c_void, Update>(orig) })
        .ok()
        .context("duplicate skill hook")
}

// TEXT loads [rcx] before virtual dispatch, unlike a method on the
// reference itself. Keep the extra indirection visible in the ABI.
type WriteText = unsafe extern "system" fn(*const *const GfxRef, *const u16) -> u8;
#[repr(C)]
#[derive(Default)]
struct GfxRef {
    vtable: usize,
    links: [usize; 3],
    context: usize,
    value: [u64; 7],
}

impl GfxRef {
    unsafe fn write(&self, setter: WriteText, text: &[u16]) -> bool {
        // GFx::Value type is at +0x20 in the managed value. Only a
        // display object (10) is allowed, including its managed variant.
        if self.vtable != REF_VTABLE
            || self.value[4] & 0x8f != 10
            || self.value[3] == 0
            || self.value[5] == 0
            || text.last() != Some(&0)
        {
            return false;
        }
        let object = self as *const GfxRef;
        unsafe { setter(&object, text.as_ptr()) != 0 }
    }
}

// 1.06 ItemText: +788 array of 0x60-byte references. The lookup constructs
// one temporary reference. Release its managed member at +28 just as the
// original item-detail code at 0x140e41a52 does, even for missing children.
unsafe fn update_field(page: usize, field: String, update: impl FnOnce(&GfxRef) -> bool) -> bool {
    let mut reference = GfxRef::default();
    let dst = &raw mut reference;
    let name = CString::new(field.as_str()).unwrap();

    unsafe {
        let find: unsafe extern "system" fn(usize, *mut GfxRef, *const i8) -> *mut GfxRef = mem::transmute(LOOKUP);

        let release: unsafe extern "system" fn(*mut u64) = mem::transmute(DROP_VALUE);
        let obj = find(page, dst, name.as_ptr());
        let ok = obj == dst
            && reference.vtable == REF_VTABLE
            && reference.value[4] & 0x8f == 10
            && reference.value[3] != 0
            && reference.value[5] != 0
            && update(&reference);
        if !ok {
            log::error!(
                "skill-page: {field} rejected, reference={:#x}, type={:#x}",
                reference.vtable,
                reference.value[4] & 0xff
            );
        }
        release(reference.value.as_mut_ptr());
        ok
    }
}
unsafe extern "system" fn picker_tick(this: usize, dt: f32, flags: usize) -> usize {
    let Some(original) = PICKER_ORIGINAL.get() else {
        return 0;
    };
    let result = unsafe { original(this, dt, flags) };
    if enabled()
        && catch_unwind(AssertUnwindSafe(|| {
            if game_menu::picker_dialog() == Some(this) {
                refresh(this, true)
            }
        }))
        .is_err()
    {
        FAILED.store(true, Ordering::Release);
        log::error!("equipment picker update failed")
    }
    result
}
unsafe extern "system" fn tick(this: usize, dt: f32, flags: usize) -> usize {
    let Some(original) = ORIGINAL.get() else { return 0 };
    let result = unsafe { original(this, dt, flags) };
    if enabled() && !picker_open() && catch_unwind(AssertUnwindSafe(|| refresh(this, false))).is_err() {
        FAILED.store(true, Ordering::Release);
        log::error!("skill-page: update failed");
    }
    result
}

#[derive(PartialEq, Eq, Copy, Clone, Debug)]
struct Row {
    picker: Option<usize>,
    owner: usize,
    indices: (u32, u32),
    generation: u64,
}
fn current(picker: Option<usize>) -> Option<Row> {
    if !menu_probe::menu_open_cached() || super::overlay_open() {
        return None;
    }
    let d = match picker {
        Some(dialog) if game_menu::picker_dialog() == Some(dialog) => game_menu::picker_detail(dialog)?,
        None if !picker_open() => game_menu::native_detail()?,
        _ => return None,
    };
    (d.available && d.index == 2).then_some(Row {
        picker,
        owner: d.address,
        indices: d.indices,
        generation: menu_probe::menu_close_generation(),
    })
}
struct Session {
    row: Row,
    ui: UiState,
    hover: Option<usize>,
    last: Vec<String>,
    backdrops: Option<[bool; PANELS]>,
    guide: Guide,
    focus: Option<usize>,
    dirty: bool,
    ready: bool,
}
// The native page-count setter (DBC940) controls the tab at +E8.
// Hide only our extra dot when this paper is shared with an ordinary item.
fn sync_tab(d: &game_menu::Detail) {
    static LAST: Mutex<Option<(usize, u64, bool)>> = Mutex::new(None);
    let Ok(mut last) = LAST.try_lock() else { return };
    let key = (d.address, menu_probe::menu_close_generation(), d.available);
    if *last == Some(key) {
        return;
    }
    let tab = d.address + 0xe8;
    if !menu_probe::has_expected_prefix(tab, &REF_VTABLE.to_le_bytes()) || !menu_probe::range_readable(tab, 0x60) {
        return;
    }
    unsafe {
        let obj = (tab as *const GfxRef).read_unaligned();
        if obj.value[4] & 0x8f != 10 || obj.value[3] == 0 || obj.value[5] == 0 {
            return;
        }
        update_field(tab, "Item_0_2".into(), |child| {
            let set: unsafe extern "system" fn(*const GfxRef, u8) = mem::transmute(VISIBLE);
            set(child, u8::from(d.available));
            true
        });
    }
    *last = Some(key);
}
fn refresh(this: usize, picker: bool) {
    let Ok(mut slot) = SESSION.try_lock() else { return };
    if !menu_probe::menu_open_cached() {
        *slot = None;
        return;
    }
    let detail = if picker {
        game_menu::picker_detail(this)
    } else {
        game_menu::native_detail()
    };
    let detail = detail.filter(|d| d.dialog == this);
    // Only observe values already collected by the dialog update. The menu
    // poller must not follow pointers into a changing skill list.
    thread_local! {
        static LAST_SKILL: std::cell::Cell<Option<(u64, u32, u32, u32, u32)>> = const { std::cell::Cell::new(None) };
    }
    let skill = detail.as_ref().and_then(|d| {
        let pages = d.skill_pages?;
        Some((menu_probe::menu_close_generation(), d.indices.0, d.indices.1, pages, d.index))
    });
    if LAST_SKILL.replace(skill) != skill {
        log::info!("skill-page: (generation, category, row, effective, index) = {skill:?}");
    }
    let Some(d) = detail else {
        *slot = None;
        return;
    };
    sync_tab(&d);
    if !d.available && d.index == 2 {
        // Use the game's own selector so its cursor follows the page reset.
        unsafe {
            let select: unsafe extern "system" fn(usize, u32) -> u8 = mem::transmute(SELECT_PAGE);
            select(d.address, 0);
        }
    }
    if d.index != 2 || !d.available {
        *slot = None;
        return;
    }
    let Some(row) = current(picker.then_some(this)) else {
        *slot = None;
        return;
    };
    if row.owner != d.address {
        return;
    }
    if slot.as_ref().is_none_or(|s| s.row != row) {
        let cfg_path = super::lock_state().cfg_path.clone();
        let opened = if picker {
            super::BindingSnapshot::load(&cfg_path).map(|snapshot| {
                let mut editor = Editor::new(row.indices.1, snapshot)?;
                editor.menu_uid = editor.uid;
                editor.menu_category = 5;
                Some(editor)
            })
        } else {
            super::open_editor(&cfg_path, None)
        };
        let editor = match opened {
            Ok(editor) => editor,
            Err(e) => {
                log::error!("skill-page: {e:#}");
                None
            }
        };
        log::info!("skill-page: row={row:?} uid={:?}", editor.as_ref().map(|e| e.uid));
        let ui = UiState {
            editor,
            cfg_path,
            game_hwnd: 0,
            client_width: 0,
            client_height: 0,
            frame_width: 0,
            frame_height: 0,
            cursor_x: 0.,
            cursor_y: 0.,
        };
        *slot = Some(Session {
            row,
            ui,
            hover: None,
            last: vec![],
            backdrops: None,
            guide: Guide::default(),
            focus: None,
            dirty: true,
            ready: false,
        });
    }
    let Some(session) = slot.as_mut() else { return };
    if !session.dirty {
        return;
    }
    let page = row.owner + 0x788 + 2 * 0x60;
    if !menu_probe::range_readable(page, 0x60) || !menu_probe::has_expected_prefix(page, &REF_VTABLE.to_le_bytes()) {
        return;
    }
    let lines = session.guide.labels(session.ui.editor.as_ref(), session.hover);
    session.dirty = false;
    let visible = session.guide.layers(session.ui.editor.as_ref());
    let focus = session
        .ui
        .editor
        .as_ref()
        .and_then(|e| session.guide.focus(e, session.hover));
    for (i, f) in fields().iter().enumerate() {
        if !f.accent() || (session.ready && (focus == Some(i)) == (session.focus == Some(i))) {
            continue;
        }
        if !unsafe {
            update_field(page, format!("BIFocus{i}"), |object| {
                let set: unsafe extern "system" fn(*const GfxRef, u8) = mem::transmute(VISIBLE);
                set(object, u8::from(focus == Some(i)));
                true
            })
        } {
            FAILED.store(true, Ordering::Release);
            return;
        }
    }
    session.focus = focus;
    if session.backdrops != Some(visible) {
        for (group, show) in visible.into_iter().enumerate() {
            // Unlike the text setter, the visibility method takes the object
            // directly (see the page iteration at 0x140dbcaf2).
            if !unsafe {
                update_field(page, format!("BIBack{group}"), |object| {
                    let set: unsafe extern "system" fn(*const GfxRef, u8) = mem::transmute(VISIBLE);
                    set(object, u8::from(show));
                    true
                })
            } {
                FAILED.store(true, Ordering::Release);
                return;
            }
        }
        session.backdrops = Some(visible);
    }
    for (i, line) in lines.iter().enumerate() {
        if session.last.get(i) == Some(line) {
            continue;
        }
        let text: Vec<_> = line.encode_utf16().chain(Some(0)).collect();
        if !unsafe {
            update_field(page, format!("BI{i}"), |object| {
                object.write(mem::transmute::<usize, WriteText>(TEXT), &text)
            })
        } {
            log::error!("skill-page: disabled native editing at field BI{i}");
            FAILED.store(true, Ordering::Release);
            session.ready = false;
            return;
        }
    }
    if !session.ready {
        log::info!("skill-page: {} GFx fields bound", lines.len());
    }
    session.ready = true;
    session.last = lines;
}

#[derive(Default)]
struct Guide {
    screen: Screen,
    target: Option<usize>,
}
#[derive(Default, Copy, Clone, PartialEq, Debug)]
enum Screen {
    #[default]
    View,
    Edit,
    Settings,
    Profiles,
}
fn key_at(n: usize) -> KeyToken {
    match n {
        11 => KeyToken::ProstheticUse,
        12 => KeyToken::ProstheticSwitch,
        _ => KeyToken::ALL_NORMAL[n],
    }
}
impl Guide {
    fn layers(&self, editor: Option<&Editor>) -> [bool; PANELS] {
        let mut active = [false; PANELS];
        let Some(e) = editor else {
            active[Panel::Empty as usize] = true;
            return active;
        };
        if let Some(m) = &e.modal {
            active[Panel::Message as usize] = true;
            active[match m.buttons.len() {
                1 => Panel::One,
                2 => Panel::Two,
                _ => Panel::Three,
            } as usize] = true;
        } else {
            let panel = match self.screen {
                Screen::View => Panel::View,
                Screen::Edit => Panel::Edit,
                Screen::Settings => Panel::Settings,
                Screen::Profiles => Panel::Profiles,
            };
            active[panel as usize] = true;
            if matches!(panel, Panel::View | Panel::Edit) {
                active[match e.slots().len() {
                    1 => Panel::Single,
                    3 => Panel::Triple,
                    _ => Panel::Pair,
                } as usize] = true;
                if panel == Panel::Edit {
                    active[Panel::ToolKeys as usize] = e.has_tool_lock_setting();
                    active[Panel::NormalKeys as usize] = e.slots().len() > 1;
                }
            }
        }
        active
    }
    fn next(&self, e: &Editor) -> Option<usize> {
        self.target
            .filter(|&n| n < e.slots().len())
            .or_else(|| e.slots().iter().position(Option::is_none))
    }
    fn labels(&self, editor: Option<&Editor>, hover: Option<usize>) -> Vec<String> {
        use Action::*;
        let active = self.layers(editor);
        let mut message = vec![String::new()];
        if let Some(m) = editor.and_then(|e| e.modal.as_ref()) {
            let mut width = 0;
            for ch in m.message.chars() {
                let w = if ch.is_ascii() { 1 } else { 2 };
                if width + w > 48 || ch == '\n' {
                    width = 0;
                    message.push(String::new());
                }
                if ch != '\n' {
                    message.last_mut().unwrap().push(ch);
                    width += w;
                }
            }
        }
        fields()
            .iter()
            .enumerate()
            .map(|(i, f)| {
                if !active[f.panel as usize] {
                    return String::new();
                }
                let Some(e) = editor else {
                    return pick("此技能不支持搓招", "No bindings for this skill").into();
                };
                let s: String = match f.cell.action {
                    Message(n) => message.get(n).cloned().unwrap_or_default(),
                    Confirm(n) => e
                        .modal
                        .as_ref()
                        .and_then(|m| m.buttons.get(n))
                        .map(|b| b.label.clone())
                        .unwrap_or_default(),
                    Scheme => format!(
                        "{}   {} / {}",
                        pick("搓招键位", "Binding"),
                        e.selected_index + 1,
                        e.schemes.len()
                    ),
                    Prev | Next if e.schemes.len() < 2 => String::new(),
                    ModePrev if !e.mode_can_prev() => String::new(),
                    ModeNext if !e.mode_can_next() => String::new(),
                    Prev | ProfilePrev | ModePrev | Adjust(_, -1) => "＜".into(),
                    Next | ProfileNext | ModeNext | Adjust(_, _) => "＞".into(),
                    Slot(n) => e
                        .slots()
                        .get(n)
                        .copied()
                        .flatten()
                        .map(i18n::key_label)
                        .unwrap_or(pick("空", "Empty"))
                        .into(),
                    Timing if !e.selected_scheme().complete() => {
                        pick("尚未设置键位，选择修改搓招开始设置", "Select Edit to bind this art").into()
                    }
                    Timing if e.slots().len() == 1 => e.mode().label().into(),
                    Timing if e.slots().len() == 2 => format!(
                        "{}{}{}",
                        pick("在 ", "Enter in order within "),
                        e.windows[0].text(),
                        pick(" 秒内依次输入", " s")
                    ),
                    Timing => format!(
                        "{} {} {}     {} {} {}",
                        pick("首键至中键", "First to second"),
                        e.windows[1].text(),
                        pick("秒", "s"),
                        pick("中键至尾键", "Second to third"),
                        e.windows[2].text(),
                        pick("秒", "s")
                    ),
                    Current => format!(
                        "{}  {}  ＞",
                        pick("当前方案", "Active"),
                        Editor::profile_label(&e.active_file)
                    ),
                    Edit => pick("修改搓招", "Edit combo").into(),
                    Add => pick("添加键位", "Add binding").into(),
                    Delete => pick("删除键位", "Delete binding").into(),
                    Settings => pick("更多设置  ＞", "Settings  ＞").into(),
                    Mode => e.mode().label().into(),
                    Hint if self.screen == Screen::Profiles => pick(
                        "新方案为空，应用后生效",
                        "New profiles start empty. Select Apply to activate.",
                    )
                    .into(),
                    Hint => match self.next(e) {
                        Some(n) => [
                            pick("请选择第一个动作", "Choose the first action"),
                            pick("请选择第二个动作", "Choose the second action"),
                            pick("请选择第三个动作", "Choose the third action"),
                        ][n],
                        None => pick("点击上方键位可重新选择动作", "Select a slot to replace its action"),
                    }
                    .into(),
                    Lock => format!(
                        "{} {}{} {}",
                        pick("多段时限", "Lock"),
                        e.tool_lock_text(),
                        if e.tool_lock_is_active() { "|" } else { "" },
                        pick("秒", "s")
                    ),
                    Key(n) => i18n::key_label(key_at(n)).into(),
                    Heading if self.screen == Screen::Profiles => pick("方案管理", "Manage profiles").into(),
                    Heading => pick("全局触发时限（秒）", "Global timing (seconds)").into(),
                    TimingLabel(n) => [
                        pick("双键间隔", "Pair interval"),
                        pick("首键至中键", "First to second"),
                        pick("中键至尾键", "Second to third"),
                    ][n]
                        .into(),
                    Window(n) => format!(
                        "{}{}",
                        e.windows[n].text(),
                        if e.windows[n].is_active() { "|" } else { "" }
                    ),
                    Profile => e
                        .selected_profile()
                        .map(|f| {
                            format!(
                                "{}{}",
                                if e.is_active_profile(f) { "● " } else { "" },
                                Editor::profile_label(f)
                            )
                        })
                        .unwrap_or_else(|| pick("无方案", "No profile").into()),
                    Name if e.profile_name_is_active() => format!("{}|", e.profile_name_text()),
                    Name if e.profile_name_text().is_empty() => pick("输入方案名", "Profile name").into(),
                    Name => e.profile_name_text().into(),
                    Apply => pick("应用方案", "Apply").into(),
                    Create => pick("新建方案", "New").into(),
                    Rename => pick("重命名", "Rename").into(),
                    Remove => pick("删除方案", "Delete").into(),
                    Save => pick("保存", "Save").into(),
                    Cancel if matches!(self.screen, Screen::Settings | Screen::Profiles) => pick("返回", "Back").into(),
                    Cancel => pick("取消", "Cancel").into(),
                    Status if e.is_dirty() => pick(
                        "尚未保存，翻页或切换招式将放弃修改",
                        "Unsaved changes will be lost on navigation",
                    )
                    .into(),
                    _ => String::new(),
                };
                let text = s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                if !text.is_empty() && (f.cell.action == Status || (hover == Some(i) && f.interactive() && !f.accent()))
                {
                    format!(r##"<font color="#f2cf92">{text}</font>"##)
                } else {
                    text
                }
            })
            .collect()
    }
    fn focus(&self, e: &Editor, hover: Option<usize>) -> Option<usize> {
        let visible = self.layers(Some(e));
        hover
            .filter(|&i| visible[fields()[i].panel as usize] && fields()[i].accent())
            .or_else(|| {
                if self.screen != Screen::Edit || e.modal.is_some() {
                    return None;
                }
                let target = self.next(e)?;
                fields()
                    .iter()
                    .position(|f| visible[f.panel as usize] && f.cell.action == Action::Slot(target))
            })
    }
    fn click(&mut self, e: &mut Editor, button: Action) -> ClickAction {
        use Action::*;
        if let Confirm(index) = button {
            let deleting = matches!(
                e.modal.as_ref().and_then(|m| m.buttons.get(index)).map(|b| &b.action),
                Some(super::ModalAction::DeleteSelectedScheme)
            );
            let last_scheme = e.schemes.len() == 1;
            let action = super::modal_action(e, index);
            if deleting {
                return if last_scheme {
                    ClickAction::ResetNow
                } else {
                    ClickAction::Save
                };
            }
            return action;
        }
        if e.modal.is_some() {
            return ClickAction::None;
        }
        if !matches!(button, Window(_)) {
            e.deactivate_windows();
        }
        if button != Lock {
            e.deactivate_tool_lock();
        }
        if button != Name {
            e.deactivate_profile_name();
        }
        match button {
            Prev => e.select_scheme((e.selected_index + e.schemes.len() - 1) % e.schemes.len()),
            Next => e.select_scheme((e.selected_index + 1) % e.schemes.len()),
            Add | Edit => {
                if button == Add && e.complete() {
                    e.add_scheme();
                }
                self.screen = Screen::Edit;
                self.target = None;
            }
            Delete if !e.selected_scheme().complete() => e.show_message(pick("尚未设置键位", "No scheme to delete")),
            Delete => e.request_delete_scheme(),
            Current => self.screen = Screen::Profiles,
            Settings => self.screen = Screen::Settings,
            ModePrev | ModeNext => {
                self.target = None;
                if button == ModePrev {
                    e.mode_prev()
                } else {
                    let old = e.slots().len();
                    let tail = e.slots()[old - 1];
                    e.mode_next();
                    if e.slots().len() > old && e.slots()[old - 1].is_some_and(|k| k.is_prosthetic()) {
                        e.click_slot(old - 1);
                        if let Some(key) = tail {
                            e.replace_key(old, key);
                        }
                        self.target = None;
                    }
                }
            }
            Slot(index) => {
                self.screen = Screen::Edit;
                self.target = Some(index);
            }
            Lock => e.activate_tool_lock(),
            Key(index) => {
                if let Some(n) = self.next(e) {
                    let key = key_at(index);
                    if key.is_prosthetic() && n + 1 != e.slots().len() {
                        e.show_message(pick("忍具键只能放在最后一位", "Tool keys must come last"));
                        return ClickAction::None;
                    }
                    e.replace_key(n, key);
                    if e.modal.is_none() {
                        self.target = None
                    }
                }
            }
            Adjust(index, step) => e.adjust_window(index, step),
            Window(index) => e.activate_window(index),
            ProfilePrev => e.profile_prev(),
            ProfileNext => e.profile_next(),
            Name => e.activate_profile_name(),
            Create => return ClickAction::CreateProfile,
            Apply | Rename | Remove => {
                if let Some(file) = e.selected_profile().map(str::to_owned) {
                    match button {
                        Apply if e.is_dirty() => e.show_apply_profile_confirm(&file),
                        Apply => return ClickAction::ApplyProfile(file),
                        Rename => return ClickAction::RenameProfile(file),
                        _ => e.show_delete_profile_confirm(&file),
                    }
                } else {
                    e.show_message(pick("没有可用方案", "No profile available"))
                }
            }
            Save => return ClickAction::Save,
            Cancel => return ClickAction::Close,
            _ => (),
        }
        ClickAction::None
    }
}
fn hit(width: i32, height: i32, x: i32, y: i32, visible: [bool; PANELS]) -> Option<usize> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let scale = (width as f32 / 1920.).min(height as f32 / 1080.);
    let px = ((x as f32 - width as f32 * 0.5) / scale + 960. - 1061.25).floor() as i32;
    let py = ((y as f32 - height as f32 * 0.5) / scale + 540. - 153.4).floor() as i32;
    fields().iter().enumerate().find_map(|(i, f)| {
        let c = f.cell;
        (visible[f.panel as usize]
            && f.interactive()
            && (c.x..c.x + c.w).contains(&px)
            && (c.y..c.y + f.height()).contains(&py))
        .then_some(i)
    })
}

fn settings_action(ui: &mut UiState) -> Result<()> {
    let e = ui.editor.as_mut().context("missing editor")?;
    if let Some(windows) = e.window_save_value().map_err(anyhow::Error::msg)? {
        crate::bindings::save_combo_windows(&ui.cfg_path, windows)?;
        crate::bindings::request_reload();
        e.mark_saved();
    }
    ui.editor = None;
    Ok(())
}

pub fn input(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> bool {
    if !matches!(msg, WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_CHAR | WM_KEYDOWN) {
        return false;
    }
    let Ok(mut slot) = SESSION.try_lock() else { return false };
    let Some(s) = slot.as_mut() else { return false };
    if !s.ready || current(s.row.picker) != Some(s.row) {
        return false;
    }
    let Some(e) = s.ui.editor.as_mut() else { return false };
    if matches!(msg, WM_KEYDOWN | WM_CHAR) {
        let name = e.profile_name_is_active();
        let lock = e.tool_lock_is_active();
        if e.modal.is_some() || (!name && !lock && e.active_window().is_none()) {
            return false;
        }
        if msg == WM_KEYDOWN {
            match w.0 {
                8 if lock => e.backspace_tool_lock(),
                8 if name => e.backspace_profile_name(),
                8 => e.backspace_window(),
                13 | 27 => {
                    e.deactivate_tool_lock();
                    e.deactivate_windows();
                    e.deactivate_profile_name();
                }
                _ => return false,
            }
        } else if let Some(ch) = char::from_u32(w.0 as u32).filter(|c| !c.is_control()) {
            if lock {
                e.push_tool_lock_char(ch)
            } else if name {
                e.push_profile_name_char(ch)
            } else {
                e.push_window_char(ch)
            }
        }
        s.dirty = true;
        return true;
    }
    let mut size = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut size) }.is_err() {
        return false;
    }
    let x = l.0 as i16 as i32;
    let y = (l.0 >> 16) as i16 as i32;
    let index = hit(size.right, size.bottom, x, y, s.guide.layers(Some(e)))
        .filter(|&i| s.last.get(i).is_some_and(|v| !v.is_empty()));
    if s.hover != index {
        s.hover = index;
        s.dirty = true;
    }
    if msg != WM_LBUTTONDOWN {
        return false;
    }
    let Some(i) = index else { return false };
    let stale = if let Some(dialog) = s.row.picker {
        game_menu::picker_detail(dialog).is_none_or(|d| !d.available || d.index != 2 || d.indices.1 != e.uid)
    } else {
        game_menu::current_selection().is_none_or(|selection| selection.uid != e.uid)
    };
    if stale {
        return false;
    }
    let button = fields()[i].cell.action;
    log::info!("skill-page: uid={} action={button:?}", e.uid);
    let action = s.guide.click(e, button);
    s.hover = None;
    if s.guide.screen == Screen::Settings && matches!(action, ClickAction::Save) {
        if let Err(error) = settings_action(&mut s.ui) {
            if let Some(editor) = &mut s.ui.editor {
                editor.show_message(&error.to_string());
            }
        }
    } else {
        super::apply_action(&mut s.ui, action);
    }
    if s.ui.editor.is_none() {
        *slot = None;
    } else {
        s.dirty = true;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_text_setter_receives_reference_slot() {
        assert_eq!(mem::size_of::<GfxRef>(), 0x60);
        assert_eq!(mem::offset_of!(GfxRef, value), 0x28);
        unsafe extern "system" fn setter(slot: *const *const GfxRef, text: *const u16) -> u8 {
            // Mirror the first load at 0x140c66236. Compare the pointer
            // before dereferencing it so the old ABI fails without crashing.
            let object = unsafe { *slot };
            if object as usize == REF_VTABLE || object.is_null() {
                return 0;
            }
            u8::from(unsafe { (*object).vtable == REF_VTABLE && *text == 0x65cb })
        }
        let mut r = GfxRef {
            vtable: REF_VTABLE,
            ..Default::default()
        };
        let text = [0x65cb, 0];
        r.value[3] = 1;
        r.value[5] = 1;
        for tag in [0, 2, 6, 8, 9, 0x48] {
            r.value[4] = tag;
            assert!(!unsafe { r.write(setter, &text) });
        }
        for tag in [10, 0x4a] {
            r.value[4] = tag;
            assert!(unsafe { r.write(setter, &text) });
        }
        r.value[5] = 0;
        assert!(!unsafe { r.write(setter, &text) });
    }

    fn text_for(g: &Guide, e: &Editor, a: Action) -> String {
        let lines = g.labels(Some(e), None);
        fields()
            .iter()
            .zip(lines)
            .find(|(f, s)| f.cell.action == a && !s.is_empty())
            .map(|(_, s)| s)
            .unwrap_or_default()
    }
    #[test]
    fn prosthetic_keys_and_lock_round_trip() {
        let (mut state, dir) = super::super::tests::conflict_state();
        let mut g = Guide::default();
        let snapshot = super::super::BindingSnapshot::load(&state.cfg_path).unwrap();
        state.editor = Editor::new(70500, snapshot);
        let e = state.editor.as_mut().unwrap();
        g.click(e, Action::Edit);
        assert!(!text_for(&g, e, Action::Key(11)).is_empty());
        g.click(e, Action::Key(11));
        assert!(e.modal.is_some());
        g.click(e, Action::Confirm(0));
        g.click(e, Action::Key(0));
        g.click(e, Action::Key(11));
        assert_eq!(e.slots()[1], Some(KeyToken::ProstheticUse));
        g.click(e, Action::Lock);
        for c in "0.85".chars() {
            e.push_tool_lock_char(c);
        }
        let a = g.click(e, Action::Save);
        super::super::apply_action(&mut state, a);
        let snapshot = super::super::BindingSnapshot::load(&state.cfg_path).unwrap();
        assert_eq!(snapshot.tool_lock_ms_for(70500), 850);
        let mut e = Editor::new(70500, snapshot).unwrap();
        assert_eq!(e.slots()[1], Some(KeyToken::ProstheticUse));
        g.click(&mut e, Action::ModePrev);
        if e.modal.is_some() {
            g.click(&mut e, Action::Confirm(0));
        }
        assert!(g.layers(Some(&e))[Panel::Single as usize]);
        assert!(text_for(&g, &e, Action::Key(0)).is_empty());
        g.click(&mut e, Action::Key(12));
        assert_eq!(e.slots(), &[Some(KeyToken::ProstheticSwitch)]);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn native_bindings_and_confirmations() {
        let (mut state, dir) = super::super::tests::conflict_state();
        let e = state.editor.as_mut().unwrap();
        let mut g = Guide::default();
        assert_eq!(text_for(&g, e, Action::Slot(1)), i18n::key_label(KeyToken::Attack));
        assert!(text_for(&g, e, Action::Save).is_empty());
        assert!(text_for(&g, e, Action::Apply).is_empty());
        g.click(e, Action::Edit);
        let action = g.click(e, Action::Save);
        super::super::apply_action(&mut state, action);
        let e = state.editor.as_mut().unwrap();
        assert!(!text_for(&g, e, Action::Confirm(1)).is_empty());
        assert!(text_for(&g, e, Action::Confirm(2)).is_empty());
        g.click(e, Action::Confirm(1));
        g.click(e, Action::Slot(0));
        assert_eq!(g.next(e), Some(0));
        let jump = KeyToken::ALL_NORMAL.iter().position(|&k| k == KeyToken::Jump).unwrap();
        g.click(e, Action::Key(jump));
        assert_eq!(e.slots()[0], Some(KeyToken::Jump));
        let action = g.click(e, Action::Save);
        super::super::apply_action(&mut state, action);
        assert!(state.editor.is_none());
        let restored = Editor::new(5200, super::super::BindingSnapshot::load(&state.cfg_path).unwrap()).unwrap();
        assert_eq!(restored.selected_keys(), vec![KeyToken::Jump, KeyToken::Attack]);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn add_replace_and_advance() {
        let (mut state, dir) = super::super::tests::conflict_state();
        let e = state.editor.as_mut().unwrap();
        let mut g = Guide::default();
        g.click(e, Action::Add);
        assert_eq!(e.schemes.len(), 2);
        g.click(e, Action::ModeNext);
        assert!(g.layers(Some(e))[Panel::Triple as usize]);
        g.click(e, Action::Slot(1));
        g.click(e, Action::Key(5));
        assert_eq!(e.slots()[1], Some(KeyToken::Attack));
        assert_eq!(g.next(e), Some(0));
        g.click(e, Action::Key(0));
        assert_eq!(g.next(e), Some(2));
        assert!(matches!(g.click(e, Action::Cancel), ClickAction::Close));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn only_reset_when_deleting_last_scheme() {
        let (mut state, dir) = super::super::tests::conflict_state();
        let e = state.editor.as_mut().unwrap();
        let mut g = Guide::default();
        let first = e.selected_keys();
        g.click(e, Action::Add);
        g.click(e, Action::Key(0));
        g.click(e, Action::Key(5));
        g.click(e, Action::Delete);
        assert!(matches!(g.click(e, Action::Confirm(0)), ClickAction::Save));
        assert_eq!(e.selected_keys(), first);
        g.click(e, Action::Delete);
        assert!(matches!(g.click(e, Action::Confirm(0)), ClickAction::ResetNow));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn profiles_are_separate_and_creation_leaves_draft_alone() {
        let (mut state, dir) = super::super::tests::conflict_state();
        let e = state.editor.as_mut().unwrap();
        let mut g = Guide::default();
        assert!(
            fields()
                .iter()
                .any(|f| f.cell.action == Action::Current && f.interactive())
        );
        g.click(e, Action::Current);
        assert!(!text_for(&g, e, Action::Apply).is_empty());
        assert!(text_for(&g, e, Action::Window(0)).is_empty());
        assert!(text_for(&g, e, Action::Save).is_empty());
        assert!(text_for(&g, e, Action::Slot(0)).is_empty());
        let keys = e.selected_keys();
        let action = g.click(e, Action::Create);
        super::super::apply_action(&mut state, action);
        let e = state.editor.as_ref().unwrap();
        assert_eq!(e.selected_keys(), keys);
        assert_ne!(e.selected_profile().unwrap(), e.active_file);
        let loaded = super::super::BindingSnapshot::load(&state.cfg_path).unwrap();
        assert!(loaded.entries_for_uid(5200).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn settings_do_not_write_art_draft() {
        let (mut state, dir) = super::super::tests::conflict_state();
        let e = state.editor.as_mut().unwrap();
        let mut g = Guide::default();
        g.click(e, Action::Settings);
        assert!(text_for(&g, e, Action::Slot(0)).is_empty());
        assert!(text_for(&g, e, Action::Apply).is_empty());
        assert!(!text_for(&g, e, Action::Window(0)).is_empty());
        g.click(e, Action::Adjust(0, 1));
        let ms = e.window_save_ms().unwrap().pair_ms;
        settings_action(&mut state).unwrap();
        let loaded = super::super::BindingSnapshot::load(&state.cfg_path).unwrap();
        assert_eq!(loaded.combo_windows.pair_ms, ms);
        assert!(loaded.entries_for_uid(5200).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn mapped_cells_on_scaled_and_letterboxed_clients() {
        for (width, height) in [(1920, 1080), (2560, 1440), (1280, 720), (3440, 1440), (1280, 1024)] {
            let scale = (width as f32 / 1920.).min(height as f32 / 1080.);
            for (i, f) in fields().iter().enumerate() {
                if !f.interactive() {
                    continue;
                }
                let c = f.cell;
                let x = width / 2 + ((101.25 + (c.x + c.w / 2) as f32) * scale) as i32;
                let y = height / 2 + ((-386.6 + (c.y + 17) as f32) * scale) as i32;
                let mut active = [false; PANELS];
                active[f.panel as usize] = true;
                assert_eq!(hit(width, height, x, y, active), Some(i));
            }
        }
    }
}
