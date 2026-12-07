//! Prosthetic-tool feature primitives and state.
//!
//! Sequence matching lives in `input::ComboWindow` now: one unified binding
//! table covers combat arts and prosthetics, and the longest contiguous suffix
//! wins. This module keeps only the prosthetic-specific state — slots,
//! equip/rollback, the multi-hit lock and the USE injection hold. `core.rs`
//! drives it: the matcher decides *what* fired, this module decides *how* the
//! tool is equipped, held and released.

use crate::{
    action::SWITCH_PROSTHETIC,
    config::{Config, ToolTail},
    frame::Frames,
    game::{self, ID, InputHandler, ItemID, UID},
    input::{ActionFrame, ArtToken},
};

pub const PROSTHETIC_SUPRESSION_DURATION: u8 = 2;
pub const PROSTHETIC_RETURN_DELAY: Frames = Frames::standard(84);

// Slot index values used by the game's equip array.
pub const PROSTHETIC_SLOT_0: u8 = 0;
pub const PROSTHETIC_SLOT_1: u8 = 2;
pub const PROSTHETIC_SLOT_2: u8 = 4;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProstheticSlot {
    S0 = PROSTHETIC_SLOT_0,
    S1 = PROSTHETIC_SLOT_1,
    S2 = PROSTHETIC_SLOT_2,
}

impl ProstheticSlot {
    #[inline(always)]
    pub fn as_slot_index(self) -> usize {
        self as usize
    }

    #[inline(always)]
    pub fn as_prosthetic_index(self) -> u32 {
        self as u32 / 2
    }
}

/// All prosthetic-specific state that used to be scattered across `Mod`.
///
/// The old `tool_first` / `tool_middle` matching state machine is gone: the
/// unified combo window in `input.rs` owns sequence memory now.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProstheticState {
    /// While set, keep injecting USE_PROSTHETIC until this tail key is released.
    pub hold_tool_tail: Option<ToolTail>,
    /// Guarantee a few USE frames after equip (tap-friendly).
    pub tool_min_use: u8,
    /// Last successfully armed prosthetic UID (for return-to-default).
    pub cur_tool: Option<UID>,
    /// Frames left after releasing tool before returning to bare-`t` default.
    pub return_default_left: u16,
    /// Frames left where switching tools is blocked; `t` refreshes for multi-hit.
    pub tool_lock_left: u16,
    pub tools_inited: bool,
    pub ejection: Option<(ItemID, ProstheticSlot)>,
    pub prosthetic_delay: u8,
}

impl ProstheticState {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Map a unified token to a prosthetic tail kind. Directions can never be the
/// tail of a prosthetic binding, so they return `None`.
pub fn tool_tail_of(token: ArtToken) -> Option<ToolTail> {
    Some(match token {
        ArtToken::ProstheticSwitch => ToolTail::Switch,
        ArtToken::ProstheticUse => ToolTail::Use,
        ArtToken::Block => ToolTail::Block,
        ArtToken::Attack => ToolTail::Attack,
        ArtToken::Interact => ToolTail::Interact,
        ArtToken::Grapple => ToolTail::Grapple,
        ArtToken::Jump => ToolTail::Jump,
        ArtToken::Sprint => ToolTail::Sprint,
        ArtToken::Crouch => ToolTail::Crouch,
        ArtToken::Up | ArtToken::Right | ArtToken::Down | ArtToken::Left => return None,
    })
}

/// Tail kind of a packed binding key; the newest token is the low nibble.
pub fn tool_tail_of_key(key: u16) -> Option<ToolTail> {
    ArtToken::from_index((key & 0xF) as u8).and_then(tool_tail_of)
}

pub fn equip_prosthetic(tool: impl ID, slot: ProstheticSlot) -> bool {
    game::set_slot(tool, slot.as_slot_index())
}

pub fn get_prosthetic_tool(slot: ProstheticSlot) -> Option<ItemID> {
    let items = &unsafe { game::player_data()?.as_ref()? }.equiped_items;
    let item_id = items[slot.as_slot_index()];
    if item_id != 256 { ItemID::new(item_id) } else { None }
}

pub fn get_active_prosthetic_slot() -> ProstheticSlot {
    let active_prosthetic = unsafe { game::player_data().unwrap().as_ref().unwrap() }.activte_prosthetic;
    match active_prosthetic {
        0 => ProstheticSlot::S0,
        1 => ProstheticSlot::S1,
        2 => ProstheticSlot::S2,
        illegal_slot => unreachable!("Illegal prosthetic slot: {illegal_slot}"),
    }
}

/// Activate an already-equipped prosthetic slot through the game's native
/// function, avoiding an inventory-row swap and the associated HUD flicker.
pub fn activate_prosthetic_slot(slot: ProstheticSlot) -> bool {
    use std::ffi::c_void;
    let character_base: *const c_void =
        unsafe { game::resolve_pointer_chain(game::WORLD_DATA, [0x88, 0x1F10, 0x10, 0xF8, 0x10, 0x18, 0x00]) };
    if character_base.is_null() {
        return false;
    }
    let unknown = unsafe { *(character_base.byte_add(0x10) as *const *const c_void) };
    if unknown.is_null() {
        return false;
    }
    game::set_equipped_prosthetic(unknown, 0, slot.as_prosthetic_index());
    true
}

pub fn locate_prosthetic_tool(tool: impl ID) -> Option<ProstheticSlot> {
    let items = &unsafe { game::player_data()?.as_ref()? }.equiped_items;
    let item_id = tool.get_item_id()?;
    [ProstheticSlot::S0, ProstheticSlot::S1, ProstheticSlot::S2]
        .into_iter()
        .find(|slot| items[slot.as_slot_index()] == item_id.get())
}

impl ProstheticState {
    pub fn revert_ejection_if_left_slot(&mut self) {
        let active_slot = get_active_prosthetic_slot();
        if let Some((ejected_tool, original_slot)) = self.ejection {
            if active_slot != original_slot {
                equip_prosthetic(ejected_tool, original_slot);
                self.ejection = None;
            }
        }
    }

    /// Equip `uid` into the **active** slot so the HUD shows it on the current highlight.
    pub fn equip_tool_uid(&mut self, uid: UID) -> bool {
        self.revert_ejection_if_left_slot();
        let active_slot = get_active_prosthetic_slot();
        let Some(want_id) = uid.get_item_id() else {
            return false;
        };

        if get_prosthetic_tool(active_slot) == Some(want_id) {
            return true;
        }

        if let Some(other_slot) = locate_prosthetic_tool(uid) {
            // Tool is already equipped: activate its native slot instead of
            // swapping inventory rows. This is the upstream approach and avoids
            // HUD flicker plus the displaced-tool round trip.
            if activate_prosthetic_slot(other_slot) {
                return true;
            }

            // Fallback for a build where the native slot-activation chain is not
            // available: preserve the old swap-into-active-slot behavior.
            let displaced = get_prosthetic_tool(active_slot);
            if equip_prosthetic(uid, active_slot) {
                if let Some(displaced) = displaced {
                    let _ = equip_prosthetic(displaced, other_slot);
                }
                return true;
            }
            return false;
        }

        // Not equipped anywhere: inject into active slot, remember what we ejected.
        let active_tool = get_prosthetic_tool(active_slot);
        if equip_prosthetic(uid, active_slot) {
            if let Some(active_tool) = active_tool {
                self.ejection.get_or_insert((active_tool, active_slot));
            }
            true
        } else {
            false
        }
    }

    pub fn return_to_default_tool(&mut self, config: &Config) {
        self.return_default_left = 0;
        self.tool_lock_left = 0;
        self.hold_tool_tail = None;
        self.tool_min_use = 0;
        if let Some(uid) = config.tool_on_t {
            if self.equip_tool_uid(uid) {
                self.cur_tool = Some(uid);
                self.prosthetic_delay = PROSTHETIC_SUPRESSION_DURATION;
            }
        }
    }

    pub fn refresh_tool_lock(&mut self, config: &Config) {
        self.tool_lock_left = config.tool_lock(self.cur_tool).as_actual();
        self.return_default_left = 0;
    }

    pub fn arm_tool(&mut self, uid: UID, tail: ToolTail, config: &Config) -> bool {
        // During lock, only allow re-arming the same tool (multi-hit via t).
        if self.tool_lock_left > 0 && self.cur_tool.is_some_and(|cur| cur != uid) {
            return false;
        }
        if self.equip_tool_uid(uid) {
            self.cur_tool = Some(uid);
            self.hold_tool_tail = Some(tail);
            self.tool_min_use = 3;
            self.prosthetic_delay = PROSTHETIC_SUPRESSION_DURATION;
            self.refresh_tool_lock(config);
            true
        } else {
            false
        }
    }

    pub fn refresh_tool_hold(&mut self, tail: ToolTail, config: &Config) {
        self.refresh_tool_lock(config);
        self.tool_min_use = self.tool_min_use.max(3);
        self.hold_tool_tail = Some(tail);
        self.prosthetic_delay = 0;
    }

    /// Multi-hit refresh: while the lock is active, pressing the same tail again
    /// (or `q`/`t`) keeps the current tool firing instead of starting a match.
    /// Returns true when the press was consumed by the lock.
    pub fn intercept_lock_press(&mut self, token: ArtToken, config: &Config) -> bool {
        if self.tool_lock_left == 0 {
            return false;
        }
        let Some(tail) = tool_tail_of(token) else {
            return false;
        };
        let same_tail = self.hold_tool_tail == Some(tail);
        let use_or_switch = matches!(tail, ToolTail::Use | ToolTail::Switch);
        if same_tail || use_or_switch {
            self.refresh_tool_hold(tail, config);
            return true;
        }
        false
    }

    /// Per-frame side effects that do not depend on matching: swallow the
    /// native switch action, keep the armed tool held, and run the multi-hit
    /// lock / return-to-default timers.
    pub fn tick_frame(&mut self, input_handler: &mut InputHandler, frame: &ActionFrame, config: &Config) {
        // `q` is reserved as a trigger key in this MOD. Always swallow the
        // native 3-slot switch action, even when no binding uses `q`.
        if frame.switch_prosthetic() {
            input_handler.action &= !SWITCH_PROSTHETIC;
            input_handler.action_b &= !SWITCH_PROSTHETIC;
            input_handler.action_c &= !SWITCH_PROSTHETIC;
        }

        // Sustain / release of the armed tool.
        if self.hold_tool_tail.is_some() || self.tool_min_use > 0 {
            let held = match self.hold_tool_tail {
                Some(ToolTail::Switch) => frame.switch_prosthetic(),
                Some(ToolTail::Use) => frame.use_prosthetic(),
                Some(ToolTail::Block) => frame.held(ArtToken::Block),
                Some(ToolTail::Attack) => frame.held(ArtToken::Attack),
                Some(ToolTail::Interact) => frame.held(ArtToken::Interact),
                Some(ToolTail::Grapple) => frame.held(ArtToken::Grapple),
                Some(ToolTail::Jump) => frame.held(ArtToken::Jump),
                Some(ToolTail::Sprint) => frame.held(ArtToken::Sprint),
                Some(ToolTail::Crouch) => frame.held(ArtToken::Crouch),
                None => false,
            };
            if self.prosthetic_delay > 0 || held || self.tool_min_use > 0 {
                self.return_default_left = 0;
            } else {
                self.hold_tool_tail = None;
            }
        }

        if self.tool_lock_left > 0 {
            self.return_default_left = 0;
            let still_firing = self.hold_tool_tail.is_some() || self.tool_min_use > 0 || self.prosthetic_delay > 0;
            if !still_firing {
                self.tool_lock_left -= 1;
                if self.tool_lock_left == 0 {
                    let is_default = config.tool_on_t.is_some() && self.cur_tool == config.tool_on_t;
                    if !is_default {
                        self.return_default_left = PROSTHETIC_RETURN_DELAY.as_actual();
                    }
                }
            }
        } else if self.return_default_left > 0 {
            self.return_default_left -= 1;
            if self.return_default_left == 0 {
                self.return_to_default_tool(config);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::pack_tokens;

    #[test]
    fn slot_indices_match_the_game_equip_array() {
        assert_eq!(ProstheticSlot::S0.as_slot_index(), 0);
        assert_eq!(ProstheticSlot::S1.as_slot_index(), 2);
        assert_eq!(ProstheticSlot::S2.as_slot_index(), 4);
    }

    #[test]
    fn tool_tail_of_key_reads_the_newest_nibble() {
        assert_eq!(
            tool_tail_of_key(pack_tokens(&[ArtToken::ProstheticUse])),
            Some(ToolTail::Use)
        );
        assert_eq!(
            tool_tail_of_key(pack_tokens(&[ArtToken::Up, ArtToken::ProstheticSwitch])),
            Some(ToolTail::Switch)
        );
        assert_eq!(
            tool_tail_of_key(pack_tokens(&[ArtToken::Up, ArtToken::Attack])),
            Some(ToolTail::Attack)
        );
        // A direction can never be a prosthetic tail.
        assert_eq!(tool_tail_of_key(pack_tokens(&[ArtToken::Up])), None);
    }

    #[test]
    fn lock_press_refreshes_only_the_own_tail_or_q_t() {
        let config = Config::default();
        let mut state = ProstheticState::new();
        state.tool_lock_left = 10;
        state.hold_tool_tail = Some(ToolTail::Block);

        assert!(state.intercept_lock_press(ArtToken::Block, &config));
        assert!(!state.intercept_lock_press(ArtToken::Up, &config));
        assert!(state.intercept_lock_press(ArtToken::ProstheticUse, &config));
        assert_eq!(state.hold_tool_tail, Some(ToolTail::Use));

        state.tool_lock_left = 0;
        assert!(!state.intercept_lock_press(ArtToken::Block, &config));
    }

    #[test]
    fn tick_frame_swallows_the_native_switch_action() {
        let config = Config::default();
        let mut state = ProstheticState::new();
        let mut input: InputHandler = unsafe { std::mem::zeroed() };
        input.action = SWITCH_PROSTHETIC;
        let frame = ActionFrame::from_held_for_test(ArtToken::ProstheticSwitch.bit(), 0)
            .with_prosthetic_keys_for_test(true, false);
        state.tick_frame(&mut input, &frame, &config);
        assert_eq!(input.action & SWITCH_PROSTHETIC, 0);
    }
}
