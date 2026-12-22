mod editor;
mod game_overlay;
mod i18n;
mod overlay_render;
mod paint_worker;
mod render;

use std::{
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
};

use anyhow::{Result, anyhow};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        Input::KeyboardAndMouse::{VK_BACK, VK_ESCAPE, VK_F, VK_F6, VK_F7, VK_RETURN},
        WindowsAndMessaging::GetClientRect,
    },
};

use crate::{
    binding_validation::BindingValidationError,
    bindings::{self, BindingSnapshot, KeyToken},
    game_menu, menu_probe,
};

use self::editor::{Editor, ModalAction, layout};

static UI_STATE: OnceLock<Mutex<UiState>> = OnceLock::new();
static UI_OPEN: AtomicBool = AtomicBool::new(false);
static FRAME_W: AtomicI32 = AtomicI32::new(0);
static FRAME_H: AtomicI32 = AtomicI32::new(0);
static CURSOR_X: AtomicI32 = AtomicI32::new(0);
static CURSOR_Y: AtomicI32 = AtomicI32::new(0);
static CURSOR_VISIBLE: AtomicBool = AtomicBool::new(false);

pub(crate) struct UiState {
    pub(crate) editor: Option<Editor>,
    pub(crate) frame_width: i32,
    pub(crate) frame_height: i32,
    pub(crate) cursor_x: f32,
    pub(crate) cursor_y: f32,
    cfg_path: PathBuf,
    game_hwnd: isize,
    client_width: i32,
    client_height: i32,
}

pub(crate) fn state() -> &'static Mutex<UiState> {
    UI_STATE.get().expect("UI state must be initialized before hooks")
}

#[inline]
pub(crate) fn overlay_open() -> bool {
    UI_OPEN.load(Ordering::Acquire)
}

pub(crate) fn frame_size() -> (i32, i32) {
    (FRAME_W.load(Ordering::Acquire), FRAME_H.load(Ordering::Acquire))
}

pub(crate) fn set_frame_size(width: i32, height: i32) {
    let width = width.max(1);
    let height = height.max(1);
    let changed = FRAME_W.swap(width, Ordering::AcqRel) != width || FRAME_H.swap(height, Ordering::AcqRel) != height;
    if changed && overlay_open() {
        paint_worker::request_repaint();
    }
}

pub(crate) fn cursor_position() -> Option<(f32, f32)> {
    if !overlay_open() || !CURSOR_VISIBLE.load(Ordering::Acquire) {
        return None;
    }
    Some((
        CURSOR_X.load(Ordering::Acquire) as f32,
        CURSOR_Y.load(Ordering::Acquire) as f32,
    ))
}

fn lock_state() -> std::sync::MutexGuard<'static, UiState> {
    match state().lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            log::error!("ui: state mutex poisoned; recovering");
            poisoned.into_inner()
        }
    }
}

pub fn start(cfg_path: PathBuf) -> Result<()> {
    i18n::set_lang(i18n::load_lang_from_cfg(&cfg_path));
    UI_STATE
        .set(Mutex::new(UiState {
            editor: None,
            frame_width: 0,
            frame_height: 0,
            cursor_x: 0.0,
            cursor_y: 0.0,
            cfg_path,
            game_hwnd: 0,
            client_width: 0,
            client_height: 0,
        }))
        .map_err(|_| anyhow!("UI state was already initialized"))?;

    paint_worker::start()?;
    game_overlay::install()?;
    log::warn!("ui: in-game overlay input/rendering ready");
    Ok(())
}

fn current_row_is_bind_target() -> bool {
    game_menu::current_selection().is_some_and(|selection| bindings::category_for_uid(selection.uid).is_some())
}

// Both shortcuts use the same binding IDs as the native menu.
fn sidestep_uid(vk: u32) -> Option<u32> {
    if vk == VK_F6.0 as u32 {
        Some(crate::config::ASHINA_SIDESTEP)
    } else if vk == VK_F7.0 as u32 {
        Some(crate::config::ASHINA_RIGHT_SIDESTEP)
    } else {
        None
    }
}

/// Called from the game's WndProc. Returns true if the message was consumed.
pub(crate) fn on_key(hwnd: HWND, vk: u32) -> bool {
    let sidestep = sidestep_uid(vk).filter(|_| crate::inventory::sidesteps_available());
    if overlay_open() {
        {
            let mut state = lock_state();
            if let Some(editor) = state.editor.as_mut() {
                if let Some(target) = sidestep {
                    if editor.uid != target {
                        editor.switch_art(target);
                        paint_worker::request_repaint();
                    }
                    return true;
                }
                if editor.profile_name_is_active() {
                    let handled = if vk == VK_BACK.0 as u32 {
                        editor.backspace_profile_name();
                        true
                    } else if vk == VK_RETURN.0 as u32 || vk == VK_ESCAPE.0 as u32 {
                        editor.deactivate_profile_name();
                        true
                    } else {
                        false
                    };
                    if handled {
                        paint_worker::request_repaint();
                        return true;
                    }
                }
                if editor.active_window().is_some() {
                    let handled = if vk == VK_BACK.0 as u32 {
                        editor.backspace_window();
                        true
                    } else if vk == VK_RETURN.0 as u32 {
                        editor.deactivate_windows();
                        true
                    } else if vk == VK_ESCAPE.0 as u32 {
                        editor.deactivate_windows();
                        true
                    } else {
                        false
                    };
                    if handled {
                        paint_worker::request_repaint();
                        return true;
                    }
                }
                if editor.tool_lock_is_active() {
                    let handled = if vk == VK_BACK.0 as u32 {
                        editor.backspace_tool_lock();
                        true
                    } else if vk == VK_RETURN.0 as u32 {
                        editor.deactivate_tool_lock();
                        true
                    } else if vk == VK_ESCAPE.0 as u32 {
                        editor.deactivate_tool_lock();
                        true
                    } else {
                        false
                    };
                    if handled {
                        paint_worker::request_repaint();
                        return true;
                    }
                }
            }
        }
        if vk == VK_ESCAPE.0 as u32 || vk == VK_F.0 as u32 {
            request_close();
            if overlay_open() {
                paint_worker::request_repaint();
            }
        }
        return true;
    }

    let menu_open = menu_probe::menu_open_cached() || menu_probe::menu_open();
    if menu_open && (sidestep.is_some() || (vk == VK_F.0 as u32 && current_row_is_bind_target())) {
        if let Err(error) = open_overlay(hwnd, sidestep) {
            log::warn!("ui: cannot open key config: {error:#}");
        }
        return true;
    }
    false
}

/// Called from the game's WndProc for WM_CHAR while the editor is open.
pub(crate) fn on_char(value: char) {
    if !overlay_open() {
        return;
    }
    let changed = {
        let mut state = lock_state();
        let Some(editor) = state.editor.as_mut() else {
            return;
        };
        if editor.profile_name_is_active() {
            editor.push_profile_name_char(value);
            true
        } else if editor.active_window().is_some() {
            editor.push_window_char(value);
            true
        } else if editor.tool_lock_is_active() {
            editor.push_tool_lock_char(value);
            true
        } else {
            return;
        }
    };
    if changed {
        paint_worker::request_repaint();
    }
}

pub(crate) fn on_mouse_move(hwnd: HWND, client_x: i32, client_y: i32) {
    if !overlay_open() {
        return;
    }
    let mut state = lock_state();
    if state.editor.is_none() {
        return;
    }
    let _ = hwnd;
    let client_w = state.client_width.max(1);
    let client_h = state.client_height.max(1);
    let (frame_w, frame_h) = frame_size();
    let frame_w = if frame_w > 1 { frame_w } else { state.frame_width.max(1) };
    let frame_h = if frame_h > 1 {
        frame_h
    } else {
        state.frame_height.max(1)
    };
    let x = (client_x as f32 * frame_w as f32 / client_w as f32).clamp(0.0, frame_w as f32 - 1.0);
    let y = (client_y as f32 * frame_h as f32 / client_h as f32).clamp(0.0, frame_h as f32 - 1.0);
    state.cursor_x = x;
    state.cursor_y = y;
    CURSOR_X.store(x.round() as i32, Ordering::Release);
    CURSOR_Y.store(y.round() as i32, Ordering::Release);
    CURSOR_VISIBLE.store(true, Ordering::Release);
}

pub(crate) fn on_mouse_click(_hwnd: HWND) {
    let mut state = lock_state();
    let Some(editor) = state.editor.as_ref() else {
        return;
    };
    let (frame_w, frame_h) = frame_size();
    let frame_w = if frame_w > 1 { frame_w } else { state.frame_width.max(1) };
    let frame_h = if frame_h > 1 {
        frame_h
    } else {
        state.frame_height.max(1)
    };
    let (panel_w, panel_h, panel_x, panel_y) = render::panel_geometry(editor, frame_w, frame_h);
    let local_x = state.cursor_x.round() as i32 - panel_x as i32;
    let local_y = state.cursor_y.round() as i32 - panel_y as i32;
    if local_x < 0 || local_y < 0 || local_x >= panel_w || local_y >= panel_h {
        return;
    }
    handle_click(&mut state, local_x, local_y, panel_w, panel_h);
}

fn open_overlay(hwnd: HWND, sidestep: Option<u32>) -> Result<()> {
    let cfg_path = {
        let state = lock_state();
        if state.editor.is_some() {
            return Ok(());
        }
        state.cfg_path.clone()
    };

    let Some(editor) = open_editor(&cfg_path, sidestep)? else {
        log::debug!("ui: F ignored; current menu row is not a keybind target");
        return Ok(());
    };

    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    let client_width = (client.right - client.left).max(1);
    let client_height = (client.bottom - client.top).max(1);
    let (frame_w, frame_h) = frame_size();
    let frame_w = if frame_w > 1 { frame_w } else { client_width };
    let frame_h = if frame_h > 1 { frame_h } else { client_height };
    FRAME_W.store(frame_w, Ordering::Release);
    FRAME_H.store(frame_h, Ordering::Release);

    let uid = editor.uid;
    let name = editor.name.clone();
    let menu_uid = editor.menu_uid;
    let menu_category = editor.menu_category;
    let (panel_w, panel_h, panel_x, panel_y) = render::panel_geometry(&editor, frame_w, frame_h);

    let mut state = lock_state();
    state.game_hwnd = hwnd.0 as isize;
    state.client_width = client_width;
    state.client_height = client_height;
    state.frame_width = frame_w;
    state.frame_height = frame_h;
    state.cursor_x = panel_x + panel_w as f32 * 0.5;
    state.cursor_y = panel_y + panel_h as f32 * 0.5;
    state.editor = Some(editor);
    CURSOR_X.store(state.cursor_x.round() as i32, Ordering::Release);
    CURSOR_Y.store(state.cursor_y.round() as i32, Ordering::Release);
    CURSOR_VISIBLE.store(true, Ordering::Release);
    game_overlay::retry_renderer_failure();
    UI_OPEN.store(true, Ordering::Release);
    game_overlay::release_cursor_clip();
    game_overlay::reset_surface();
    paint_worker::clear();
    paint_worker::request_repaint();
    log::warn!(
        "ui: opened in-game key config uid={} name={} from menu uid={} category={}",
        uid,
        name,
        menu_uid,
        menu_category
    );
    Ok(())
}

fn open_editor(cfg_path: &std::path::Path, sidestep: Option<u32>) -> Result<Option<Editor>> {
    let snapshot = BindingSnapshot::load(cfg_path)?;
    if let Some(uid) = sidestep {
        return Ok(Editor::new(uid, snapshot));
    }
    let Some(selection) = game_menu::current_selection() else {
        return Ok(None);
    };
    if bindings::category_for_uid(selection.uid).is_none() {
        return Ok(None);
    }
    let uid = selection.uid;
    if matches!(uid, crate::config::ASHINA_SIDESTEP | crate::config::ASHINA_RIGHT_SIDESTEP)
        && !crate::inventory::sidesteps_available()
    {
        return Ok(None);
    }
    let Some(mut editor) = Editor::new(uid, snapshot) else {
        return Ok(None);
    };
    editor.menu_uid = selection.uid;
    editor.menu_category = selection.category;
    Ok(Some(editor))
}

fn request_close() {
    let mut state = lock_state();
    request_close_state(&mut state);
}

fn request_close_state(state: &mut UiState) {
    let close = if let Some(editor) = state.editor.as_mut() {
        if editor.modal.is_some() {
            // Esc / F while a dialog is open only dismisses that dialog.
            editor.modal_cancel();
            false
        } else {
            editor.request_close();
            editor.modal.is_none()
        }
    } else {
        false
    };
    if close {
        close_overlay(state);
    }
}

fn close_overlay(state: &mut UiState) {
    UI_OPEN.store(false, Ordering::Release);
    CURSOR_VISIBLE.store(false, Ordering::Release);
    game_overlay::reset_surface();
    paint_worker::clear();
    state.editor = None;
    state.game_hwnd = 0;
}

#[derive(Debug)]
enum ClickAction {
    None,
    Close,
    Save,
    SaveSchemes(Vec<Vec<KeyToken>>, bool),
    ResetNow,
    Cancel,
    ApplyProfile(String),
    DeleteProfile(String),
    RenameProfile(String),
    CreateProfile,
}

fn click_action(editor: &mut Editor, w: i32, h: i32, x: i32, y: i32) -> ClickAction {
    let l = layout(editor, w, h);

    if let Some(panel) = l.modal_panel {
        if panel.contains(x, y) {
            for (index, button) in l.modal_buttons.iter().copied().enumerate() {
                if button.contains(x, y) {
                    return match editor.take_modal_action(index) {
                        Some(ModalAction::Dismiss) | None => ClickAction::None,
                        Some(ModalAction::SaveAndClose) => ClickAction::Save,
                        Some(ModalAction::DiscardAndClose) => ClickAction::Close,
                        Some(ModalAction::ApplyMode(mode)) => {
                            editor.apply_mode(mode);
                            ClickAction::None
                        }
                        Some(ModalAction::OverwriteAndSave(schemes)) => ClickAction::SaveSchemes(schemes, true),
                        Some(ModalAction::ResetAndClose) => ClickAction::ResetNow,
                        Some(ModalAction::DeleteSelectedScheme) => {
                            editor.delete_selected_scheme();
                            ClickAction::None
                        }
                        Some(ModalAction::ApplyProfile(name)) => ClickAction::ApplyProfile(name),
                        Some(ModalAction::DeleteProfile(name)) => ClickAction::DeleteProfile(name),
                    };
                }
            }
        }
        return ClickAction::None;
    }
    if editor.modal.is_some() {
        return ClickAction::None;
    }

    if l.switch_art.contains(x, y) {
        editor.switch_art(editor.switch_target());
        return ClickAction::None;
    }

    // Bottom buttons win over everything else: on small panels the key grid can
    // overlap them, and a swallowed Save click would look like a no-op.
    if l.save.contains(x, y) {
        return ClickAction::Save;
    }
    if l.reset.contains(x, y) {
        editor.request_reset();
        return ClickAction::None;
    }
    if l.cancel.contains(x, y) {
        return ClickAction::Cancel;
    }

    for (index, rect) in l.window_inputs.iter().copied().enumerate() {
        if rect.contains(x, y) {
            editor.activate_window(index);
            return ClickAction::None;
        }
    }
    if l.profile_prev.contains(x, y) {
        editor.profile_prev();
        return ClickAction::None;
    }
    if l.profile_next.contains(x, y) {
        editor.profile_next();
        return ClickAction::None;
    }
    if l.profile_name_input.contains(x, y) {
        editor.activate_profile_name();
        return ClickAction::None;
    }
    if l.profile_apply.contains(x, y) {
        let Some(name) = editor.selected_profile().map(ToOwned::to_owned) else {
            editor.show_message(i18n::pick("还没有可应用的存档。", "There is no profile to apply yet."));
            return ClickAction::None;
        };
        if editor.is_dirty() {
            editor.show_apply_profile_confirm(&name);
            return ClickAction::None;
        }
        return ClickAction::ApplyProfile(name);
    }
    if l.profile_new.contains(x, y) {
        return ClickAction::CreateProfile;
    }
    if l.profile_rename.contains(x, y) {
        let Some(name) = editor.selected_profile().map(ToOwned::to_owned) else {
            editor.show_message(i18n::pick(
                "还没有可重命名的存档。",
                "There is no profile to rename yet.",
            ));
            return ClickAction::None;
        };
        return ClickAction::RenameProfile(name);
    }
    if l.profile_delete.contains(x, y) {
        let Some(name) = editor.selected_profile().map(ToOwned::to_owned) else {
            editor.show_message(i18n::pick("还没有可删除的存档。", "There is no profile to delete yet."));
            return ClickAction::None;
        };
        editor.show_delete_profile_confirm(&name);
        return ClickAction::None;
    }
    if let Some(input) = l.tool_lock_input {
        if input.contains(x, y) {
            editor.activate_tool_lock();
            return ClickAction::None;
        }
    }
    if editor.tool_lock_is_active() {
        editor.deactivate_tool_lock();
    }
    if editor.active_window().is_some() {
        editor.deactivate_windows();
    }
    if editor.profile_name_is_active() {
        editor.deactivate_profile_name();
    }

    for (index, rect) in l.scheme_buttons.iter().copied().enumerate() {
        if rect.contains(x, y) {
            editor.select_scheme(index);
            return ClickAction::None;
        }
    }
    if l.add_scheme.contains(x, y) {
        editor.add_scheme();
        return ClickAction::None;
    }
    if l.delete_scheme.contains(x, y) {
        editor.request_delete_scheme();
        return ClickAction::None;
    }

    if editor.mode_is_switchable() && l.mode_left.contains(x, y) {
        editor.mode_prev();
        return ClickAction::None;
    }
    if editor.mode_is_switchable() && l.mode_right.contains(x, y) {
        editor.mode_next();
        return ClickAction::None;
    }
    for (index, slot) in l.slots.iter().enumerate() {
        if slot.contains(x, y) {
            editor.click_slot(index);
            return ClickAction::None;
        }
    }
    for item in &l.grid {
        if item.rect.contains(x, y) {
            if item.disabled {
                editor.show_message(i18n::pick(
                    "当前版本暂不支持该键位",
                    "This key is not supported in this version.",
                ));
            } else if let Some(token) = item.token {
                editor.click_key(token);
            }
            return ClickAction::None;
        }
    }
    ClickAction::None
}

fn handle_click(state: &mut UiState, x: i32, y: i32, w: i32, h: i32) {
    paint_worker::request_repaint();
    let action = {
        let Some(editor) = state.editor.as_mut() else {
            return;
        };
        click_action(editor, w, h, x, y)
    };

    match action {
        ClickAction::None => {}
        ClickAction::Close => close_overlay(state),
        ClickAction::Save => save_editor(state),
        ClickAction::SaveSchemes(schemes, overwrite) => save_editor_schemes(state, schemes, overwrite),
        ClickAction::ResetNow => reset_editor_binding(state),
        ClickAction::Cancel => request_close_state(state),
        ClickAction::ApplyProfile(name) => apply_profile_action(state, &name),
        ClickAction::DeleteProfile(name) => delete_profile_action(state, &name),
        ClickAction::RenameProfile(name) => rename_profile_action(state, &name),
        ClickAction::CreateProfile => create_profile_action(state),
    }
}

fn save_editor(state: &mut UiState) {
    if let Some(editor) = state.editor.as_ref() {
        log::warn!(
            "ui: save request uid={} schemes={} dirty={}",
            editor.uid,
            editor.schemes.len(),
            editor.is_dirty()
        );
    }
    let schemes = {
        let Some(editor) = state.editor.as_mut() else {
            return;
        };
        if !editor.complete() {
            editor.show_message(i18n::pick(
                "请先完成所有方案的键位配置",
                "Complete every scheme before saving.",
            ));
            return;
        }

        if let Err(message) = editor.tool_lock_save_value() {
            editor.show_message(&message);
            return;
        }
        if let Err(message) = editor.window_save_ms() {
            editor.show_message(&message);
            return;
        }

        let schemes = editor.all_keys();
        match editor.snapshot.validate_scheme_set(editor.uid, &schemes) {
            Ok(()) => schemes,
            Err(BindingValidationError::Occupied) => {
                let conflicts = editor.snapshot.conflicting_entries(editor.uid, &schemes);
                let mut names = Vec::new();
                for entry in conflicts {
                    let name = editor
                        .snapshot
                        .name(entry.uid)
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| format!("UID {}", entry.uid));
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
                let conflict_names = if names.is_empty() {
                    i18n::pick("其他技能/忍具", "another combat art / prosthetic").to_string()
                } else {
                    names.join("、")
                };
                editor.show_overwrite_confirm(&conflict_names, schemes);
                return;
            }
            Err(error) => {
                editor.show_message(&i18n::validation_error(error));
                return;
            }
        }
    };

    save_editor_schemes(state, schemes, false);
}

fn save_editor_schemes(state: &mut UiState, schemes: Vec<Vec<KeyToken>>, overwrite: bool) {
    let tool_lock_ms = {
        let Some(editor) = state.editor.as_ref() else {
            return;
        };
        match editor.tool_lock_save_value() {
            Ok(value) => value,
            Err(message) => {
                if let Some(editor) = state.editor.as_mut() {
                    editor.show_message(&message);
                }
                return;
            }
        }
    };
    let windows = {
        let Some(editor) = state.editor.as_ref() else {
            return;
        };
        match editor.window_save_value() {
            Ok(value) => value,
            Err(message) => {
                if let Some(editor) = state.editor.as_mut() {
                    editor.show_message(&message);
                }
                return;
            }
        }
    };
    let result = {
        let Some(editor) = state.editor.as_ref() else {
            return;
        };
        if overwrite {
            bindings::save_ui_schemes_overwrite(&state.cfg_path, &editor.snapshot, editor.uid, schemes, tool_lock_ms)
        } else {
            bindings::save_ui_schemes(&state.cfg_path, &editor.snapshot, editor.uid, schemes, tool_lock_ms)
        }
    };

    match result {
        Ok(()) => {
            if let Some(windows) = windows {
                if let Err(error) = bindings::save_combo_windows(&state.cfg_path, windows) {
                    if let Some(editor) = state.editor.as_mut() {
                        editor.show_message(&format!("{}: {error:#}", i18n::pick("保存失败", "Save failed"),));
                    }
                    return;
                }
            }
            let (uid, name, mode, scheme_count) = state
                .editor
                .as_ref()
                .map(|editor| (editor.uid, editor.name.clone(), editor.mode(), editor.schemes.len()))
                .unwrap_or((0, String::new(), editor::BindingMode::Two, 0));
            bindings::request_reload();
            log::warn!("ui: saved uid={uid} name={name} mode={mode:?} schemes={scheme_count} overwrite={overwrite}");
            close_overlay(state);
        }
        Err(error) => {
            if let Some(editor) = state.editor.as_mut() {
                editor.show_message(&format!("{}: {error:#}", i18n::pick("保存失败", "Save failed"),));
            }
        }
    }
}

fn apply_profile_action(state: &mut UiState, file: &str) {
    match bindings::apply_profile(&state.cfg_path, file) {
        Ok(()) => {
            bindings::request_reload();
            reload_editor(state);
            log::warn!("ui: applied profile file={file}");
        }
        Err(error) => {
            if let Some(editor) = state.editor.as_mut() {
                editor.show_message(&format!(
                    "{}: {error:#}",
                    i18n::pick("应用存档失败", "Apply profile failed")
                ));
            }
        }
    }
}

/// Rebuild the open editor from the (re)loaded active keybinds.
fn reload_editor(state: &mut UiState) {
    let Some((uid, menu_uid, menu_category)) = state
        .editor
        .as_ref()
        .map(|editor| (editor.uid, editor.menu_uid, editor.menu_category))
    else {
        return;
    };
    match BindingSnapshot::load(&state.cfg_path) {
        Ok(snapshot) => {
            if let Some(mut editor) = Editor::new(uid, snapshot) {
                editor.menu_uid = menu_uid;
                editor.menu_category = menu_category;
                state.editor = Some(editor);
                paint_worker::request_repaint();
            }
        }
        Err(error) => log::warn!("ui: cannot reload keybinds: {error:#}"),
    }
}

/// Create a new profile file from what the editor currently shows. The new
/// file is selected but not switched to; `应用存档` does the switch.
fn create_profile_action(state: &mut UiState) {
    let Some(editor) = state.editor.as_mut() else {
        return;
    };
    if !editor.complete() {
        editor.show_message(i18n::pick(
            "请先完成所有方案的键位配置",
            "Complete every scheme before saving.",
        ));
        return;
    }
    if let Err(message) = editor.window_save_ms() {
        editor.show_message(&message);
        return;
    }
    let tool_lock_ms = match editor.tool_lock_save_value() {
        Ok(value) => value,
        Err(message) => {
            editor.show_message(&message);
            return;
        }
    };
    let schemes = editor.all_keys();
    if let Err(error) = editor.snapshot.validate_scheme_set(editor.uid, &schemes) {
        let message = match error {
            BindingValidationError::Occupied => i18n::pick(
                "键位与其他技能/忍具冲突，请先调整后再新建存档。",
                "Those keys are already used by another skill; adjust them first.",
            )
            .to_string(),
            other => i18n::validation_error(other),
        };
        editor.show_message(&message);
        return;
    }
    let raw_name = editor.next_profile_name();
    let suffix = match bindings::sanitize_profile_name(&raw_name) {
        Ok(suffix) => suffix,
        Err(error) => {
            editor.show_message(&error.to_string());
            return;
        }
    };
    let windows = editor.window_save_value().unwrap_or(None);
    let uid = editor.uid;
    let snapshot = editor.snapshot.clone();

    let result = bindings::save_ui_schemes(&state.cfg_path, &snapshot, uid, schemes, tool_lock_ms).and_then(|()| {
        if let Some(windows) = windows {
            bindings::save_combo_windows(&state.cfg_path, windows)?;
        }
        bindings::create_profile(&state.cfg_path, &suffix)
    });

    match result {
        Ok(file) => {
            let profiles = bindings::list_profiles(&state.cfg_path);
            let active = bindings::active_bind_file_name(&state.cfg_path);
            if let Some(editor) = state.editor.as_mut() {
                editor.set_profiles(profiles, active);
                if let Some(index) = editor.profiles.iter().position(|name| name == &file) {
                    editor.profile_selected = index;
                }
                editor.clear_profile_name();
                editor.deactivate_profile_name();
                editor.mark_saved();
            }
            paint_worker::request_repaint();
            log::warn!("ui: created profile file={file}");
        }
        Err(error) => {
            if let Some(editor) = state.editor.as_mut() {
                editor.show_message(&format!(
                    "{}: {error:#}",
                    i18n::pick("新建存档失败", "Create profile failed")
                ));
            }
        }
    }
}

fn rename_profile_action(state: &mut UiState, file: &str) {
    let Some(editor) = state.editor.as_mut() else {
        return;
    };
    let raw_name = editor.profile_name_text().trim().to_string();
    if raw_name.is_empty() {
        editor.show_message(i18n::pick(
            "请先在「存档名」里输入新名称",
            "Type a new name in the profile name field first.",
        ));
        return;
    }
    let suffix = match bindings::sanitize_profile_name(&raw_name) {
        Ok(suffix) => suffix,
        Err(error) => {
            editor.show_message(&error.to_string());
            return;
        }
    };
    match bindings::rename_profile(&state.cfg_path, file, &suffix) {
        Ok(new_file) => {
            reload_editor(state);
            if let Some(editor) = state.editor.as_mut() {
                editor.clear_profile_name();
                editor.deactivate_profile_name();
                if let Some(index) = editor.profiles.iter().position(|name| name == &new_file) {
                    editor.profile_selected = index;
                }
                paint_worker::request_repaint();
            }
            log::warn!("ui: renamed profile {file} -> {new_file}");
        }
        Err(error) => {
            if let Some(editor) = state.editor.as_mut() {
                editor.show_message(&format!("{}: {error:#}", i18n::pick("重命名失败", "Rename failed")));
            }
        }
    }
}

fn delete_profile_action(state: &mut UiState, file: &str) {
    match bindings::delete_profile(&state.cfg_path, file) {
        Ok(()) => {
            reload_editor(state);
            log::warn!("ui: deleted profile file={file}");
        }
        Err(error) => {
            if let Some(editor) = state.editor.as_mut() {
                editor.show_message(&format!(
                    "{}: {error:#}",
                    i18n::pick("删除存档失败", "Delete profile failed")
                ));
            }
        }
    }
}

fn reset_editor_binding(state: &mut UiState) {
    let (uid, name) = match state.editor.as_ref() {
        Some(editor) => (editor.uid, editor.name.clone()),
        None => return,
    };
    match bindings::reset_ui_binding(&state.cfg_path, uid) {
        Ok(()) => {
            bindings::request_reload();
            log::warn!("ui: reset uid={uid} name={name}");
            close_overlay(state);
        }
        Err(error) => {
            if let Some(editor) = state.editor.as_mut() {
                editor.show_message(&format!("{}: {error:#}", i18n::pick("重置失败", "Reset failed"),));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::editor::Editor;

    fn conflict_state() -> (UiState, std::path::PathBuf) {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("bi-conflict-{unique}"));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("battle_instinct.cfg");
        std::fs::write(&cfg, "").unwrap();
        std::fs::write(
            dir.join(bindings::KEYBIND_FILE),
            r#"{"version":3,"bindings":[{"uid":7100,"keys":["Interact","Attack"]}]}"#,
        )
        .unwrap();
        let snapshot = BindingSnapshot::load(&cfg).unwrap();
        let mut editor = Editor::new(5200, snapshot).unwrap();
        editor.click_key(KeyToken::Interact);
        editor.click_key(KeyToken::Attack);
        let state = UiState {
            editor: Some(editor),
            frame_width: 800,
            frame_height: 900,
            cursor_x: 0.0,
            cursor_y: 0.0,
            cfg_path: cfg.clone(),
            game_hwnd: 0,
            client_width: 800,
            client_height: 900,
        };
        (state, dir)
    }

    #[test]
    fn sidestep_button_preserves_edits_and_switches_between_sides() {
        let (state, dir) = conflict_state();
        let mut editor = state.editor.unwrap();
        editor.menu_uid = editor.uid;
        let original = editor.all_keys();
        let click = |e: &mut Editor| {
            let l = layout(e, 560, 900);
            let button = l.switch_art;
            assert!(l.title.r < button.l && l.category.r < button.l && button.b < l.mode.t);
            click_action(e, 560, 900, button.l + 1, button.t + 1);
        };
        click(&mut editor);
        assert!(editor.modal.is_some());
        assert_eq!(editor.all_keys(), original);
        assert_eq!(editor.uid, 5200);

        let mut editor = Editor::new(7100, editor.snapshot).unwrap();
        editor.menu_uid = 7100;
        click(&mut editor);
        assert_eq!(editor.uid, crate::config::ASHINA_SIDESTEP);
        click(&mut editor);
        assert_eq!(editor.uid, crate::config::ASHINA_RIGHT_SIDESTEP);
        assert!(!editor.name.starts_with("UID "));
        click(&mut editor);
        assert_eq!(editor.uid, crate::config::ASHINA_SIDESTEP);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sidestep_editor_needs_no_game_selection_or_new_cfg() {
        let (state, dir) = conflict_state();
        assert_eq!(sidestep_uid(VK_F.0 as u32), None);
        let open = |key| open_editor(&state.cfg_path, sidestep_uid(key)).unwrap().unwrap();
        let mut editor = open(VK_F6.0 as u32);
        assert_eq!(editor.uid, crate::config::ASHINA_SIDESTEP);
        assert!(!editor.name.starts_with("UID "));
        editor.click_key(KeyToken::Left);
        editor.click_key(KeyToken::Interact);
        bindings::save_ui_schemes(&state.cfg_path, &editor.snapshot, editor.uid, editor.all_keys(), None).unwrap();
        let mut right = open(VK_F7.0 as u32);
        assert_eq!(right.uid, crate::config::ASHINA_RIGHT_SIDESTEP);
        right.click_key(KeyToken::Right);
        right.click_key(KeyToken::Attack);
        bindings::save_ui_schemes(&state.cfg_path, &right.snapshot, right.uid, right.all_keys(), None).unwrap();
        let saved = open(VK_F6.0 as u32);
        assert_eq!(saved.selected_keys(), vec![KeyToken::Left, KeyToken::Interact]);
        let saved = open(VK_F7.0 as u32);
        assert_eq!(saved.selected_keys(), vec![KeyToken::Right, KeyToken::Attack]);
        assert_eq!(saved.snapshot.entries_for_uid(7100).len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saving_occupied_keys_asks_before_overwriting() {
        let (mut state, dir) = conflict_state();
        save_editor(&mut state);
        let modal = state
            .editor
            .as_ref()
            .unwrap()
            .modal
            .as_ref()
            .expect("overwrite modal should be shown");
        assert!(matches!(modal.buttons[0].action, ModalAction::OverwriteAndSave(_)));
        assert!(matches!(modal.buttons[1].action, ModalAction::Dismiss));
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn save_button_click_requests_save() {
        let (mut state, dir) = conflict_state();
        let (w, h) = (560, 1013);
        let l = layout(state.editor.as_ref().unwrap(), w, h);
        let (x, y) = ((l.save.l + l.save.r) / 2, (l.save.t + l.save.b) / 2);
        let action = {
            let editor = state.editor.as_mut().unwrap();
            click_action(editor, w, h, x, y)
        };
        assert!(matches!(action, ClickAction::Save), "save click must not be swallowed");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn overwrite_button_runs_the_overwriting_save() {
        let (mut state, dir) = conflict_state();
        save_editor(&mut state);
        let (w, h) = (560, 1013);
        let l = layout(state.editor.as_ref().unwrap(), w, h);
        let rect = l.modal_buttons[0];
        let (x, y) = ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2);
        let action = {
            let editor = state.editor.as_mut().unwrap();
            click_action(editor, w, h, x, y)
        };
        let ClickAction::SaveSchemes(schemes, overwrite) = action else {
            panic!("overwrite button must request an overwriting save");
        };
        assert!(overwrite);
        let snapshot = state.editor.as_ref().unwrap().snapshot.clone();
        bindings::save_ui_schemes_overwrite(&state.cfg_path, &snapshot, 5200, schemes, None).unwrap();
        let json = std::fs::read_to_string(dir.join(bindings::KEYBIND_FILE)).unwrap();
        assert!(json.contains("\"uid\":5200"));
        assert!(!json.contains("\"uid\":7100"));
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn save_click_wins_over_an_overlapping_key_grid() {
        let (mut state, dir) = conflict_state();
        // A short panel makes the key grid overlap the bottom buttons.
        let (w, h) = (560, 680);
        let l = layout(state.editor.as_ref().unwrap(), w, h);
        let (x, y) = ((l.save.l + l.save.r) / 2, (l.save.t + l.save.b) / 2);
        assert!(l.grid.iter().any(|item| item.rect.contains(x, y)));

        let action = {
            let editor = state.editor.as_mut().unwrap();
            click_action(editor, w, h, x, y)
        };
        assert!(
            matches!(action, ClickAction::Save),
            "save must win over overlapping grid cells"
        );

        // The click reaches the save flow, which asks before overwriting.
        save_editor(&mut state);
        assert!(matches!(
            state.editor.as_ref().unwrap().modal.as_ref().unwrap().buttons[0].action,
            ModalAction::OverwriteAndSave(_)
        ));
        let _ = std::fs::remove_dir_all(dir);
    }
}
