use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::{
    action::{self, ATTACK, BLOCK, CROUCH, GRAPPLE, INTERACT, JUMP, SPRINT, USE_PROSTHETIC, VANILLA_ART_INPUT},
    bindings,
    config::{Config, Release, StepSide, ToolTail},
    device::{Gamepad, KeyHoldTracker, install_physical_w_tracker, is_key_down, is_physical_w_down},
    features::{
        combat_art::{
            ART_INPUT_PAUSE_DURATION, ATTACK_SUPRESSION_DURATION, BLOCK_INJECTION_DURATION, CombatArt, CombatArtState,
            Countdown, EMPOWERED_MORTAL_DRAW, HIGH_MONK, ICHIMONJI, ICHIMONJI_DOUBLE, MORTAL_DRAW, PRAYING_STRIKES,
            PRAYING_STRIKES_EXORCISM, SENPO_LEAPING_KICKS, SHADOWFALL, SHADOWRUSH, SLOT_SWAP_SETTLE_DURATION,
            art_fallback, combat_art_slot_matches, combo_action_mask, set_combat_art,
        },
        deathblow_paper,
        emblem_cap::Emblem,
        flow::Flow,
        paper_guard,
        prosthetic::{self, ProstheticState},
    },
    game::{self, ID, UID},
    input::{ActionFrame, ArtCombo, ArtToken, DirectionBuffer},
    menu_probe,
};

//----------------------------------------------------------------------------
//
//  Basic constants
//
//----------------------------------------------------------------------------

// MOD behavior
/// Hold the experimental synthetic W for 3 game ticks.
const PRETURN_W_FRAMES: u16 = 3;
/// Ticks the direct yaw write stays armed while the player gives no direction
/// input. Re-armed every tick, so two ticks keep it on continuously.
const REALIGN_HOLD_TICKS: u8 = 2;
/// After any direction input, realign stays cancelled for this many frames
/// (~0.75 s at 60 fps) so stopping does not snap the character around. Pressing
/// guard with the guard switch on overrides the cooldown. Overridable through
/// the cfg (`回正冷却` / `realign cooldown`, in frames).
const DEFAULT_REALIGN_COOLDOWN: u16 = 45;
/// Upper bound for the cfg value; 10 s is far beyond anything usable.
const MAX_REALIGN_COOLDOWN: u16 = 600;
/// Block frames to inject when starting a combo-fired combat art.
/// Extra settle frames after swapping combat-art slot before mod injects B+A.
/// After tool lock expires, wait ~1.4s before returning to bare-`t` default.
/// Window for first key → q/t; default ~0.3s @60fps, overridable via cfg.

//----------------------------------------------------------------------------
//
//  Actual content of the mod
//
//----------------------------------------------------------------------------

pub struct Mod {
    cfg_path: PathBuf,
    config: Config,
    base_config: Config,
    availability: Availability,
    /// Sorted, deduplicated UIDs to check. Rebuilt only when the base config
    /// changes instead of allocating/sorting on every availability refresh.
    availability_uids: Vec<UID>,
    emblem: Emblem,
    flow: Flow,
    combat_art: CombatArtState,
    sidestep_suppressed: u64,
    disable_block: bool,
    /// Four opt-in switches. All may change while the game is running.
    realign: RealignCfg,
    /// Frames left before the realign is allowed again after a direction input.
    realign_cooldown: u16,
    attack_turn: crate::features::facing_probe::attack_turn::Window,
    step_input: StepInput,
    /// Synthetic W owned by the pre-turn experiment. While `remaining` is
    /// nonzero, combo direction detection ignores this W.
    pretend_w_down: bool,
    pretend_w_remaining: u16,
    pretend_w_release_after_frame: bool,
    pretend_w_mask_after: u8,
    action_frame: ActionFrame,
    direction: DirectionBuffer,
    /// Crouch is a pulse action on some binds; learn the physical key so the
    /// "first key held" combo rule still works while that key is down.
    crouch_hold: KeyHoldTracker,
    prev_crouch_action: bool,
    /// Prosthetic-tool state machine, grouped in its feature module.
    prosthetic: ProstheticState,
    /// `None` when `no_gamepad.enable` is present: keyboard-only players and
    /// startup diagnosis can skip the gilrs HID enumeration entirely.
    gamepad: Option<Gamepad>,
}

impl Mod {
    pub fn realign_config(&self) -> RealignCfg {
        self.realign
    }

    pub fn sync_realign(&mut self) {
        let Some(next) = crate::realign_menu::current(self.realign) else { return };
        if next == self.realign {
            return;
        }
        // Drop requests from the previous frame before facing_probe::tick.
        crate::features::facing_probe::cancel_hold();
        if self.realign.guard && !next.guard {
            self.release_pretend_w();
        }
        if next.moving != self.realign.moving {
            // Do not turn an already-held sprint into a fresh dodge press.
            self.step_input.advance(false, false);
        }
        if next.action != self.realign.action {
            self.attack_turn = Default::default();
        }
        self.realign = next;
    }

    pub fn new(path: impl AsRef<Path>) -> anyhow::Result<Mod> {
        let cfg_path = path.as_ref().to_path_buf();
        let no_gamepad = cfg_path
            .parent()
            .map(|dir| dir.join("no_gamepad.enable").is_file())
            .unwrap_or(false);
        let cfg_text = std::fs::read_to_string(&cfg_path)?;
        let base_config = bindings::load_effective_config_from_text(&cfg_path, &cfg_text)?;
        let config = base_config.clone();
        let availability_uids = collect_availability_uids(&base_config);
        let emblem = Emblem::from_text(&cfg_text);
        let flow = Flow::from_text(&cfg_text);
        paper_guard::init_from_text(&cfg_text);
        deathblow_paper::init_from_text(&cfg_text);
        let combat_art = CombatArtState::new(config.pair_window(), config.stage_window(), config.tail_window());
        install_physical_w_tracker();
        let mut modification = Mod {
            cfg_path: cfg_path.clone(),
            config,
            base_config,
            availability: Availability::default(),
            availability_uids,
            emblem,
            flow,
            gamepad: if no_gamepad {
                log::warn!("gamepad: disabled by no_gamepad.enable");
                None
            } else {
                Some(Gamepad::new()?)
            },
            combat_art,
            sidestep_suppressed: 0,
            action_frame: ActionFrame::default(),
            direction: DirectionBuffer::new(),
            crouch_hold: KeyHoldTracker::new(),
            prev_crouch_action: false,
            prosthetic: ProstheticState::new(),
            disable_block: false,
            realign: realign_cfg_from_text(&cfg_text),
            realign_cooldown: 0,
            attack_turn: Default::default(),
            step_input: StepInput::default(),
            pretend_w_down: false,
            pretend_w_remaining: 0,
            pretend_w_release_after_frame: false,
            pretend_w_mask_after: 0,
        };
        modification.refresh_combo_masks();
        Ok(modification)
    }

    /// Rebuild the matcher's pending masks from the effective binding table.
    /// Cheap (one 4096-slot pass) and only needed when bindings change.
    fn refresh_combo_masks(&mut self) {
        let (prefix1, prefix2) = self.config.combos.prefix_masks();
        self.combat_art.combo.set_prefix_masks(prefix1, prefix2);
    }

    fn refresh_available_bindings(&mut self, force: bool) {
        if force {
            self.availability = Availability::default();
        }
        let now = Instant::now();
        let Some(key) = self.availability.due(AvailabilityKey::current(), now) else {
            return;
        };
        let owned: Vec<_> = self
            .availability_uids
            .iter()
            .copied()
            .filter(|uid| uid.get_item_id().is_some())
            .collect();
        // Commit only a stable scan. The menu edge remains pending on failure.
        if AvailabilityKey::current() != Some(key) {
            self.availability.key = None;
            return;
        }
        if !self.availability.commit(key, now, owned) {
            return;
        }
        let mut config = self.base_config.clone();
        filter_config_by_availability_with(&mut config, |uid| self.availability.owned.binary_search(&uid).is_ok());
        log::warn!("keybinds: available filter bindings={}", config.combos.len());
        self.config = config;
        self.refresh_combo_masks();
        self.reset_binding_runtime_state();
    }

    fn reset_binding_runtime_state(&mut self) {
        self.sidestep_suppressed = 0;
        self.combat_art.combo.clear();
        self.crouch_hold.clear();
        self.prev_crouch_action = false;
        self.combat_art.clear_fire();
        self.combat_art.queued_art = None;
        self.combat_art.queue_flush_left = 0;
        self.combat_art.queue_flush_skip_tick = false;
        self.combat_art.cur_art = None;
        self.combat_art.attack_delay = 0;
        self.prosthetic.prosthetic_delay = 0;
        self.combat_art.injected_blocks = 0;
        self.disable_block = false;
        self.combat_art.pending_rl_attack = false;
        self.combat_art.suppress_late_rl_skill = false;
        self.prosthetic.hold_tool_tail = None;
        self.prosthetic.tool_min_use = 0;
        self.prosthetic.cur_tool = None;
        self.prosthetic.return_default_left = 0;
        self.prosthetic.tool_lock_left = 0;
        self.prosthetic.tools_inited = false;
        self.pretend_w_release_after_frame = false;
        self.pretend_w_mask_after = 0;
    }

    /// Cancel the synthetic W when gameplay processing is paused (menu/overlay)
    /// so a held key cannot leak into the next gameplay frame.
    pub fn cancel_pretend_w(&mut self) {
        self.attack_turn = Default::default();
        self.step_input = StepInput::default();
        self.release_pretend_w();
    }

    fn press_pretend_w(&mut self) {
        if self.pretend_w_down {
            return;
        }
        unsafe {
            keybd_event(VK_W.0 as u8, 0x11, KEYBD_EVENT_FLAGS(0), 0);
        }
        self.pretend_w_down = true;
        self.pretend_w_release_after_frame = false;
        self.pretend_w_mask_after = 0;
        log::warn!("PRETURN W down");
    }

    fn release_pretend_w(&mut self) {
        if self.pretend_w_down {
            unsafe {
                keybd_event(VK_W.0 as u8, 0x11, KEYEVENTF_KEYUP, 0);
            }
            self.pretend_w_down = false;
            self.pretend_w_mask_after = 2;
            log::debug!("PRETURN W up");
        }
        self.pretend_w_remaining = 0;
        self.pretend_w_release_after_frame = false;
    }

    /// Called after the game's original process_input. Releases W only after
    /// the third original tick has consumed it.
    pub fn after_process_input(&mut self) {
        if self.pretend_w_release_after_frame {
            self.release_pretend_w();
        }
    }

    /// Advance the single W pulse. Returns true while the synthetic W must be
    /// hidden from combo direction detection, including a short post-release guard.
    fn step_pretend_w(&mut self) -> bool {
        if !self.pretend_w_down {
            if self.pretend_w_mask_after > 0 {
                self.pretend_w_mask_after -= 1;
                return true;
            }
            return false;
        }
        if self.pretend_w_remaining > 1 {
            self.pretend_w_remaining -= 1;
            if self.pretend_w_remaining == 1 {
                self.pretend_w_release_after_frame = true;
            }
        } else {
            self.pretend_w_release_after_frame = true;
        }
        true
    }

    /// Start a 3-frame W pulse, but only when the player is not already giving
    /// a movement direction. The action bits are untouched.
    fn inject_pretend_w(&mut self, w_down: bool, stick_active: bool, reason: &str) {
        if self.pretend_w_down || w_down || stick_active {
            return;
        }
        self.press_pretend_w();
        self.pretend_w_remaining = PRETURN_W_FRAMES;
        log::warn!("PRETURN start reason={reason} frames={}", PRETURN_W_FRAMES);
    }

    pub fn process_input(&mut self, input_handler: &mut game::InputHandler) {
        if bindings::take_reload_request() {
            match bindings::load_effective_config(&self.cfg_path) {
                Ok(config) => {
                    self.base_config = config;
                    self.availability_uids = collect_availability_uids(&self.base_config);
                    self.refresh_available_bindings(true);
                    log::warn!("keybinds: runtime config reloaded");
                }
                Err(error) => {
                    log::error!("keybinds: reload failed: {error:#}");
                }
            }
        }
        self.refresh_available_bindings(false);
        let has_bindings = !self.config.combos.is_empty();

        self.emblem.tick();
        paper_guard::tick_refunds();
        self.flow.tick();
        deathblow_paper::tick();

        /***** pre-turn experiment: 3-frame W pulse *****/
        let injected_w_active = self.step_pretend_w();

        /***** keystates *****/
        let polled_w = is_key_down(VK_W);
        let hook_w = is_physical_w_down();
        let w_down = forward_down(polled_w, hook_w, injected_w_active);
        let a_down = is_key_down(VK_A);
        let s_down = is_key_down(VK_S);
        let d_down = is_key_down(VK_D);

        /***** update combat-art directions (WASD / left stick) *****/
        let (stick, gp_newly_down) = match self.gamepad.as_mut() {
            Some(gamepad) => (gamepad.get_left_pos(), gamepad.take_new_buttons()),
            None => (None, 0),
        };
        let (combo_up, combo_right, combo_down, combo_left) =
            self.direction.update(stick, w_down, d_down, s_down, a_down);

        // Crouch can be emitted as a short action pulse even while the input is
        // physically held. Learn the exact same-frame press edge (keyboard key
        // or gamepad button) so the first-key hold check used by two/three-key
        // combos remains valid, mirroring how the keyboard side uses its own
        // newly-down snapshot.
        let crouch_action = input_handler.action & CROUCH != 0;
        let newly_down = self.crouch_hold.update();
        if crouch_action && !self.prev_crouch_action {
            self.crouch_hold.learn(newly_down, gp_newly_down);
            if newly_down.iter().all(|bits| *bits == 0) && gp_newly_down != 0 {
                log::debug!("CROUCH_HOLD learn gamepad buttons={gp_newly_down:#010b}");
            }
        }
        self.prev_crouch_action = crouch_action;
        if let Some(gamepad) = self.gamepad.as_ref() {
            self.crouch_hold.set_gamepad_state(gamepad.buttons_held());
        }
        let crouch_held = crouch_action || self.crouch_hold.held();

        // Single edge-detection pass. Combat art and prosthetic both consume
        // this frame, so the 11 token edges are no longer computed twice.
        self.action_frame.update(
            input_handler,
            combo_up,
            combo_right,
            combo_down,
            combo_left,
            crouch_held,
        );
        if self.action_frame.pressed(ArtToken::Up) {
            log::debug!("COMBO_UP polled_w={polled_w} hook_w={hook_w} preturn_mask={injected_w_active}");
        }

        /***** parse the action bitflags from the shared frame *****/
        let attacking = self.action_frame.held(ArtToken::Attack);
        let blocking = self.action_frame.held(ArtToken::Block);
        // Both tokens follow the game's logical action bits, so in-game key remaps
        // and gamepad bindings keep working. `e` = interact/action, `f` = grapple/hook.
        let using_tool = self.action_frame.use_prosthetic();
        let jumping = self.action_frame.held(ArtToken::Jump);
        let dodging = self.action_frame.dodging();
        let attacked_just_now = self.action_frame.pressed(ArtToken::Attack);
        let blocked_just_now = self.action_frame.pressed(ArtToken::Block);
        let used_tool_just_now = self.action_frame.use_prosthetic_pressed();

        // Guard presses keep the old synthetic-W fallback alive for the case
        // where the camera hook could not be installed.
        let mut preturn_reason: Option<&'static str> = None;
        if blocked_just_now && self.realign.guard {
            preturn_reason = Some("block_press");
        }

        /***** prosthetic: init and per-frame side effects only *****/
        if !self.prosthetic.tools_inited {
            self.prosthetic.tools_inited = true;
            if self.config.tool_on_t.is_some() {
                self.prosthetic.return_to_default_tool(&self.config);
            }
        }

        /***** unified combo match: 3 -> 2 -> 1, first complete wins *****/
        // One buffer serves combat arts and prosthetics: the binding table alone
        // decides what a sequence releases, so the longest contiguous suffix is
        // matched without any per-system priority.
        self.combat_art.combo.begin_frame(self.action_frame.held_mask());
        let mut matched_key: Option<u16> = None;
        if has_bindings {
            let config = &self.config;
            for token in ArtToken::ALL {
                if !self.action_frame.pressed(token) {
                    continue;
                }
                // A prosthetic in its multi-hit lock refreshes on its own tail
                // (or q/t) instead of starting a new sequence.
                if self.prosthetic.intercept_lock_press(token, config) {
                    continue;
                }
                if let Some(key) = self.combat_art.combo.push_and_match(token, |key| config.is_bound(key)) {
                    matched_key = Some(key);
                    break;
                }
            }
        } else {
            self.combat_art.combo.clear();
        }
        let mut completed_art: Option<(UID, ArtCombo)> = None;
        let mut sidestep = None;
        if let Some(key) = matched_key {
            match self.config.resolve(key) {
                Some(Release::Art(uid)) => completed_art = Some((uid, ArtCombo::from_packed(key))),
                Some(step @ Release::Sidestep(_)) if !crate::inventory::sidestep_available(step.uid()) => {}
                Some(Release::Sidestep(side)) => {
                    sidestep = Some((side, ArtCombo::from_packed(key)));
                    self.combat_art.clear_fire();
                    self.combat_art.clear_queued();
                    self.combat_art.attack_delay = 0;
                    self.combat_art.injected_blocks = 0;
                    log::debug!("ASHINA_SIDESTEP combo={key:#x} side={side:?}");
                }
                Some(Release::Tool(uid)) => {
                    if let Some(tail) = prosthetic::tool_tail_of_key(key) {
                        if !self.prosthetic.arm_tool(uid, tail, &self.config) {
                            log::debug!("TOOL_ARM_FAIL uid={uid} tail={tail:?}");
                        }
                    }
                }
                None => {}
            }
        }

        apply_sidestep(&mut input_handler.action, &mut self.sidestep_suppressed, sidestep);

        /***** prosthetic per-frame side effects (q/t swallow, hold, lock, return) *****/
        self.prosthetic
            .tick_frame(input_handler, &self.action_frame, &self.config);

        let late_rl_rejected = self.combat_art.combo.take_late_rl_rejected();
        if late_rl_rejected {
            self.combat_art.suppress_late_rl_skill = true;
            log::debug!("ART_RL_LATE reject — suppress B+A until block released");
        }
        /***** end sustained fire early on external jump/dodge or last token release *****/
        let combo_owns_jump = self.combat_art.combo_suppress_mask & JUMP != 0;
        let combo_owns_sprint = self.combat_art.combo_suppress_mask & SPRINT != 0;
        let external_jump = jumping && !combo_owns_jump;
        let external_dodge = dodging && !combo_owns_sprint;
        if external_jump || external_dodge {
            if self.combat_art.fire_busy() {
                log::debug!(
                    "ART_ABORT external_jump={} external_dodge={}",
                    external_jump,
                    external_dodge
                );
            }
            self.combat_art.clear_fire();
            self.combat_art.clear_queued();
        } else if let Some(token) = self.combat_art.hold_for_attack {
            if !self.combat_art.combo.token_held(token) && self.combat_art.art_tap_frames == 0 {
                if !self.combat_art.art_attack_latched {
                    // Released during settle / prime (common for quick `ee`): still fire a short
                    // B+A inject instead of cancelling into a bare block.
                    self.combat_art.art_tap_frames = ART_INPUT_PAUSE_DURATION.saturating_add(3);
                    log::debug!(
                        "ART_RELEASE→TAP hold={:?} tap={}",
                        token,
                        self.combat_art.art_tap_frames
                    );
                } else {
                    log::debug!("ART_RELEASE hold={:?} (key up)", token);
                    self.combat_art.end_fire_for_queue(self.config.art_queue_delay());
                }
            }
        }

        /***** query the desired combat art *****/
        let mut performed_block_free_art_just_now = false;
        let performed_art_just_now = sidestep.is_none() && blocking && attacked_just_now && !late_rl_rejected;
        let mut pending_rl = false;
        if !self.combat_art.swapout_countdown.is_done() {
            // fix buggy behavior of sakura dance, ashina cross and one mind
            // One Mind has two windows for animation bugs to happen
            // one after pressing ATTACK (sheathing) and one after releasing ATTACK (drawing)
            // the current (ugly) solution is to apply the cooldown after pressing ATTACK,
            // but only start counting it down after ATTACK is released
            self.combat_art.swapout_countdown.count_on(!attacking);
        }

        let desired_art = if let Some((uid, combo)) = completed_art {
            // Longest contiguous suffix matched (e.g. r↑, ↑e, ee, rl, or a triple).
            if let Some(hold) = combo.last() {
                self.combat_art.combo.clear();
                let is_rl = combo.is_rl();
                if self.combat_art.fire_busy() && !is_rl {
                    // Sustained fire still running: queue and flush after release + delay.
                    log::debug!(
                        "ART_QUEUE uid={} hold={:?} busy cur={:?}",
                        uid,
                        hold,
                        self.combat_art.cur_art
                    );
                    self.combat_art.queued_art = Some((uid, hold));
                    // Delay starts when current fire ends, not when queued.
                    self.combat_art.queue_flush_left = 0;
                    self.combat_art.queue_flush_skip_tick = false;
                    None
                } else {
                    if is_rl && self.combat_art.fire_busy() {
                        log::debug!("ART_RL_PREEMPT busy cur={:?} -> uid={}", self.combat_art.cur_art, uid);
                        self.combat_art.clear_fire();
                        self.combat_art.clear_queued();
                    }
                    log::debug!(
                        "ART_HIT uid={} hold={:?} cur_before={:?} already={} swapout_done={}",
                        uid,
                        hold,
                        self.combat_art.cur_art,
                        self.combat_art.cur_art == Some(uid),
                        self.combat_art.swapout_countdown.is_done(),
                    );
                    performed_block_free_art_just_now = true;
                    pending_rl = true;
                    self.combat_art.combo_suppress_mask = combo_action_mask(combo);
                    let held = self.combat_art.combo.token_held(hold);
                    self.combat_art.arm_combo_fire(hold, held);
                    self.combat_art.clear_queued();
                    Some(uid)
                }
            } else {
                None
            }
        } else if !self.combat_art.fire_busy() {
            if let Some((uid, hold)) = self.combat_art.try_flush_queued() {
                log::debug!("ART_FLUSH_QUEUE uid={} hold={:?}", uid, hold);
                performed_block_free_art_just_now = true;
                pending_rl = true;
                let held = self.combat_art.combo.token_held(hold);
                self.combat_art.arm_combo_fire(hold, held);
                Some(uid)
            } else {
                None
            }
        } else {
            None
        };

        // The old "bare `r` → default ∅ art" fallback is gone: the cfg no longer
        // carries keybinds and the JSON editor only allows 2–3 key schemes, so
        // an empty-combo entry could never be bound. A lone `r` now only guards.

        // if combat art switching happens too quick after performing certain combat arts
        // animation of other unrelated combat arts can be triggered
        if performed_art_just_now || performed_block_free_art_just_now && self.combat_art.swapout_countdown.is_done() {
            self.combat_art.swapout_countdown = Countdown::new(self.combat_art.cur_art.swapout_cooldown())
        }

        /***** equip the desired combat art (or its fallback version) *****/
        let mut art_swapped_this_hit = false;
        if let Some(desired_art) = desired_art {
            let mut desired_art = desired_art;
            loop {
                if combat_art_slot_matches(desired_art) {
                    self.combat_art.cur_art = Some(desired_art);
                    break;
                }
                if set_combat_art(desired_art) {
                    art_swapped_this_hit = true;
                    self.combat_art.cur_art = Some(desired_art);
                    self.combat_art.attack_delay = ATTACK_SUPRESSION_DURATION;
                    break;
                }
                desired_art = match desired_art {
                    ICHIMONJI_DOUBLE => ICHIMONJI,
                    PRAYING_STRIKES_EXORCISM => PRAYING_STRIKES,
                    HIGH_MONK => SENPO_LEAPING_KICKS,
                    SHADOWFALL => SHADOWRUSH,
                    EMPOWERED_MORTAL_DRAW => MORTAL_DRAW,
                    _ => {
                        break;
                    }
                }
            }
        }
        // Auto rl: after settle (attack_delay), fire with short BLOCK + hold-tied ATTACK.
        if pending_rl {
            self.combat_art.pending_rl_attack = true;
            let settle = if art_swapped_this_hit {
                SLOT_SWAP_SETTLE_DURATION
            } else {
                ATTACK_SUPRESSION_DURATION
            };
            if self.combat_art.attack_delay < settle {
                self.combat_art.attack_delay = settle;
                log::debug!(
                    "ART_SETTLE swapped={} delay={} hold={:?}",
                    art_swapped_this_hit,
                    self.combat_art.attack_delay,
                    self.combat_art.hold_for_attack
                );
            }
        }

        /***** action injection *****/
        // Legacy block injection for paths that still set injected_blocks.
        // Combo-fired arts use hold_for_attack + art_block_inject_left instead.
        if performed_block_free_art_just_now {
            // Combo path: sustained fire starts after attack_delay (see below).
        } else if self.combat_art.injected_blocks >= 1 {
            if external_jump || external_dodge {
                // External DODGE/JUMP cancels the art; combo-owned jump/sprint bits are
                // suppressed instead of being allowed to preempt the injection.
                self.combat_art.injected_blocks = 0
            } else if self.combat_art.cur_art.is_sheathed() {
                // hold BLOCK for sheathing attacks as long as ATTACK is held until:
                // 1. the player decides to hold BLOCK by themself (that usually means cancelling)
                // 2. the player released the attack
                if attacking && !blocking {
                    input_handler.action |= BLOCK;
                } else {
                    self.combat_art.injected_blocks = 0;
                }
            } else if self.combat_art.injected_blocks < BLOCK_INJECTION_DURATION {
                // inject just a few frames for other art
                input_handler.action |= BLOCK;
                self.combat_art.injected_blocks += 1;
            }
        }

        /***** action supression *****/
        if used_tool_just_now {
            self.disable_block = true;
        }
        if blocked_just_now || performed_block_free_art_just_now || !using_tool {
            self.disable_block = false;
        }
        if self.disable_block {
            input_handler.action &= !BLOCK;
        }

        // --- Combat-art input takeover ---
        // Real keyboard B+A must never reach the skill slot; only mod-injected B+A (below) may
        // activate arts. While waiting for the next key of block-first combos, also strip
        // stray ATTACK so held-l + new block cannot vanilla-fire before the combo completes.
        if has_bindings && self.combat_art.combo.awaiting_block_combo() && blocking {
            action::strip_input(input_handler, ATTACK);
        }
        if has_bindings && blocking && attacking {
            action::strip_input(input_handler, VANILLA_ART_INPUT);
        }
        if self.combat_art.suppress_late_rl_skill && !blocking {
            self.combat_art.suppress_late_rl_skill = false;
        }

        // Post-swap: suppress stray ATTACK without B+A (whirlwind-on-switch bug).
        if self.combat_art.attack_delay > 0 {
            action::strip_input(input_handler, ATTACK);
            self.combat_art.attack_delay -= 1;
        }
        // Start BLOCK prime only after settle. Must run even on the frame delay hits 0,
        // otherwise sustained fire below opens B+A one frame early (then prime runs late),
        // which is the Shadowfall "first cast after swap → trailing R1" bug.
        if self.combat_art.attack_delay == 0 && self.combat_art.pending_rl_attack {
            self.combat_art.pending_rl_attack = false;
            self.combat_art.art_input_pause_left = ART_INPUT_PAUSE_DURATION;
        }

        // The combo keys themselves must never reach the game's native action
        // handling once the combo has been recognized (guard/sprint/jump/crouch
        // animations can otherwise preempt the MOD's BLOCK+ATTACK injection).
        if self.combat_art.combo_suppress_mask != 0 {
            // Suppress only the current logical action. Do NOT clear action_b/
            // action_c here: the game uses them as press/hold history, and
            // clearing them every frame would turn the injected B+A into a new
            // attack edge on every frame (repeated sheathing for Ashina Cross /
            // One Mind instead of a sustained ready-to-draw state).
            input_handler.action &= !self.combat_art.combo_suppress_mask;
        }

        // Sustained art fire:
        // 1) first N frames: pause synthetic input (all combo keys suppressed)
        // 2) then: inject BLOCK+ATTACK while the last combo token is held
        //    (charge / multi-hit). For `ee`, the last token is Interact.
        if self.combat_art.attack_delay == 0 {
            if let Some(token) = self.combat_art.hold_for_attack {
                let held = self.combat_art.combo.token_held(token);
                let tapping = self.combat_art.art_tap_frames > 0;
                if held || tapping {
                    if self.combat_art.art_input_pause_left > 0 {
                        // Hold both keys for a short pause so the game does not
                        // see an early attack edge, then inject B+A directly.
                        self.combat_art.art_input_pause_left -= 1;
                    } else {
                        action::or_input(input_handler, VANILLA_ART_INPUT);
                        self.combat_art.art_attack_latched = true;
                    }
                    if tapping && !held {
                        self.combat_art.art_tap_frames -= 1;
                        if self.combat_art.art_tap_frames == 0 {
                            self.combat_art.end_fire_for_queue(self.config.art_queue_delay());
                        }
                    }
                }
            }
        }
        // Prosthetic: settle a few frames after equip, then inject USE while tail held (or min tap).
        // When the combo tail is r/l/e/f, strip that vanilla action so ↑r / ↑e / ↑f fires the
        // tool directly (like swallowing SWITCH for q), not "block first, then use".
        if self.prosthetic.prosthetic_delay != 0 {
            input_handler.action &= !USE_PROSTHETIC;
            self.prosthetic.prosthetic_delay -= 1;
        } else if self.prosthetic.hold_tool_tail.is_some() || self.prosthetic.tool_min_use > 0 {
            input_handler.action |= USE_PROSTHETIC;
            if self.prosthetic.tool_min_use > 0 {
                self.prosthetic.tool_min_use -= 1;
            }
        }
        match self.prosthetic.hold_tool_tail {
            Some(ToolTail::Block) => input_handler.action &= !BLOCK,
            Some(ToolTail::Attack) => input_handler.action &= !ATTACK,
            Some(ToolTail::Interact) => input_handler.action &= !INTERACT,
            Some(ToolTail::Grapple) => {
                input_handler.action &= !GRAPPLE;
                input_handler.action_b &= !GRAPPLE;
                input_handler.action_c &= !GRAPPLE;
            }
            Some(ToolTail::Jump) => action::strip_input(input_handler, JUMP),
            Some(ToolTail::Sprint) => action::strip_input(input_handler, SPRINT),
            Some(ToolTail::Crouch) => action::strip_input(input_handler, CROUCH),
            _ => {}
        }

        // Do this last: the game's own process_input call happens after this
        // function returns, while our combo direction pass above already used
        // the real (uninjected) W state.
        let stick_active = stick.is_some_and(|(x, y)| x.abs() > 0.15 || y.abs() > 0.15);
        let moving = w_down || a_down || s_down || d_down || stick_active;
        // A direction input cancels the realign and arms a 1 s cooldown, so
        // stopping does not immediately snap the character to the camera. The
        // cooldown is bypassed only by guarding while the guard switch is on.
        if moving {
            self.realign_cooldown = self.realign.cooldown;
        } else if self.realign_cooldown > 0 {
            self.realign_cooldown -= 1;
        }
        let sprinting = self.action_frame.held(ArtToken::Sprint);
        // The shared sprint key stays down across the step transition. Keep
        // aim through startup, then yield to sustained sprint.
        let stepping = self.step_input.press(sprinting, dodging);
        let busy = blocking || attacking || using_tool || jumping
            || sidestep.is_some() || combo_owns_sprint
            || crouch_held || self.action_frame.held(ArtToken::Grapple)
            || self.action_frame.held(ArtToken::Interact);
        let keys = [w_down, d_down, s_down, a_down];
        let keyboard = self.step_input.keyboard(keys);
        let (x, y) = if stick_active { stick.unwrap_or_default() } else { keyboard };
        let direction = (w_down != s_down) || (a_down != d_down) || stick_active
            || (stepping && (x != 0. || y != 0.));
        self.step_input.advance(self.realign.moving && direction && !busy, stepping);
        if self.realign.moving && direction {
            let active = crate::features::facing_probe::movement::input(
                movement_wanted(self.realign, direction, busy || (sprinting && self.step_input.aim_ticks == 0)),
                self.action_frame.held_mask(),
                stepping,
            );
            if !active {
                self.step_input.advance(false, false);
            } else if self.step_input.hint_ticks > 0 {
                let hint = ground_step_hint(input_handler.action, x, y);
                input_handler.action |= hint;
                if stepping {
                    log::info!("GROUND_STEP direction=({x:.2},{y:.2}) hint={hint:#x}");
                }
            }
        }
        let wanted = realign_wanted(
            self.realign,
            moving,
            blocking,
            attacking || using_tool,
            sprinting,
            self.realign_cooldown,
        );
        let plain = self.realign.action && !blocking && !using_tool
            && !jumping && !sprinting && !dodging && !crouch_held && sidestep.is_none()
            && !combo_owns_sprint && self.combat_art.hold_for_attack.is_none()
            && plain_attack_input(input_handler.action);
        let disabled = crate::features::facing_probe::realign_disabled();
        let start = attack_turn_requested(wanted, attacked_just_now, input_handler.action);
        let forward = w_down && !a_down && !s_down && !d_down && !stick_active;
        let aiming = self.attack_turn.update(
            plain && !disabled && (forward || (!moving && !direction))
                && (!attacked_just_now || input_handler.action & ATTACK != 0),
            attacked_just_now, start, forward, attacking,
        );
        if disabled {
            // `facing_off.enable`: hands off the facing completely, including the
            // synthetic-W fallback, so vanilla behaviour can be observed.
            crate::features::facing_probe::cancel_hold();
        } else if aiming || (plain && attacking) {
            // Keep the entire press free of yaw writes, even if the attack
            // was suppressed, aim was unavailable or the cooldown just expired.
            crate::features::facing_probe::cancel_hold();
        } else if crate::features::facing_probe::can_realign() {
            if wanted {
                // The native-turn experiments (manipulator move-vector
                // injection, BehaviorTurn forced turn, direct TimeAct request)
                // never reproduced the vanilla turn animation; see
                // `docs/转身动画接口调研.md` §7–§8. The realign is the direct
                // yaw write: correct facing, no turn animation.
                crate::features::facing_probe::hold_for(REALIGN_HOLD_TICKS);
            } else {
                crate::features::facing_probe::cancel_hold();
            }
        } else if let Some(reason) = preturn_reason {
            // Camera pointer not captured yet (first seconds, or an unsupported
            // build): keep the old synthetic-W behaviour.
            self.inject_pretend_w(w_down, stick_active, reason);
        }
    }
}

/// Poll W just like A/S/D. The hook can miss a press or release, so only
/// trust it while our own pre-turn pulse (including its release guard)
/// makes the polled state ambiguous.
fn forward_down(polled: bool, physical_hook: bool, injected_w_active: bool) -> bool {
    if injected_w_active { physical_hook } else { polled }
}

// The input handler measures duration for all 33 action channels. The player
// script reads this otherwise unused pair for one update (see ashina_step.hks).
// Never synthesize a dodge: a rejected request must not fall back to a step.
fn apply_sidestep(action: &mut u64, suppressed: &mut u64, request: Option<(StepSide, ArtCombo)>) {
    *suppressed &= *action;
    if let Some((side, combo)) = request {
        *suppressed |= combo_action_mask(combo);
        *action |= match side {
            StepSide::Left => (1 << 22) | (1 << 23),
            StepSide::Right => (1 << 22) | (1 << 24),
        };
    }
    *action &= !*suppressed;
}

fn collect_availability_uids(config: &Config) -> Vec<UID> {
    let mut uids: Vec<UID> = config
        .combos
        .values()
        .filter(|release| !matches!(release, Release::Sidestep(_)))
        .map(Release::uid)
        .collect();
    for release in config.combos.values() {
        if let Release::Art(mut uid) = release {
            while let Some(base) = art_fallback(uid) {
                uids.push(base);
                uid = base;
            }
        }
    }
    uids.extend(config.tool_multi_lock_secs.keys().copied());
    uids.extend(config.tool_on_t);
    uids.extend(config.tool_on_q);
    uids.sort_unstable();
    uids.dedup();
    uids
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AvailabilityKey {
    owner: game::PlayerKey,
    base: usize,
    menu: u64,
}

impl AvailabilityKey {
    fn current() -> Option<Self> {
        Some(Self {
            owner: game::PlayerKey::current()?,
            base: game::inventory_base()?,
            menu: menu_probe::menu_close_generation(),
        })
    }
}

#[derive(Default)]
struct Availability {
    key: Option<AvailabilityKey>,
    recheck: Option<Instant>,
    owned: Vec<UID>,
}

impl Availability {
    fn due(&mut self, current: Option<AvailabilityKey>, now: Instant) -> Option<AvailabilityKey> {
        if current.is_none() {
            self.key = None;
        }
        current.filter(|key| self.key != Some(*key) || self.recheck.is_some_and(|time| now >= time))
    }

    fn commit(&mut self, key: AvailabilityKey, now: Instant, owned: Vec<UID>) -> bool {
        let changed = self
            .key
            .is_none_or(|old| old.owner != key.owner || old.base != key.base)
            || self.owned != owned;
        // An allocated bag can briefly be empty. Verify once after the load or menu edge.
        self.recheck = (self.key != Some(key)).then(|| now + Duration::from_secs(1));
        self.key = Some(key);
        self.owned = owned;
        changed
    }
}

fn resolve_available_art_with<F>(uid: UID, available: &mut F) -> Option<UID>
where
    F: FnMut(UID) -> bool,
{
    let mut current = uid;
    loop {
        if available(current) {
            return Some(current);
        }
        current = art_fallback(current)?;
    }
}

fn filter_config_by_availability_with<F>(config: &mut Config, mut available: F)
where
    F: FnMut(UID) -> bool,
{
    // Combat arts fall back to their base version when the upgraded one is not
    // owned; prosthetic tools have no fallback chain.
    let previous = std::mem::take(&mut config.combos);
    for (key, release) in previous.iter() {
        let resolved = match release {
            Release::Sidestep(_) => Some(release),
            Release::Art(uid) => resolve_available_art_with(uid, &mut available).map(Release::Art),
            Release::Tool(uid) => available(uid).then_some(Release::Tool(uid)),
        };
        if let Some(resolved) = resolved {
            config.combos.insert(key, resolved);
        }
    }

    if config.tool_on_t.is_some_and(|uid| !available(uid)) {
        config.tool_on_t = None;
    }
    if config.tool_on_q.is_some_and(|uid| !available(uid)) {
        config.tool_on_q = None;
    }
    config.tool_multi_lock_secs.retain(|uid, _| available(*uid));
}

/// Which situations realign the facing to the camera's forward direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RealignCfg {
    pub moving: bool,
    /// Blocking / deflecting.
    pub guard: bool,
    /// Sprint key held without a direction.
    pub sprint: bool,
    /// Attacking, casting a combat art or using a prosthetic.
    pub action: bool,
    /// Frames the realign stays cancelled after a direction input.
    pub cooldown: u16,
}

impl Default for RealignCfg {
    fn default() -> Self {
        Self {
            guard: false,
            moving: false,
            sprint: false,
            action: false,
            cooldown: DEFAULT_REALIGN_COOLDOWN,
        }
    }
}

pub(crate) fn realign_cfg_from_text(text: &str) -> RealignCfg {
    let mut cfg = RealignCfg::default();
    for line in text.lines() {
        let Some((key, value)) = split_cfg_key_value(line) else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        if let Some(switch) = RealignSwitch::parse(&key) {
            *switch.field(&mut cfg) = parse_cfg_bool(value);
        } else if matches!(key.as_str(), "回正冷却" | "回正冷却帧" | "realign cooldown" | "realign cooldown frames") {
            if let Some(frames) = parse_cfg_u16(value) {
                cfg.cooldown = frames.min(MAX_REALIGN_COOLDOWN);
            }
        }
    }
    cfg
}

/// Parse a decimal frame count; the trailing unit words (`帧`, `f`, `frames`) are
/// ignored, so `回正冷却: 30帧` and `realign cooldown: 30` both work.
fn parse_cfg_u16(raw: &str) -> Option<u16> {
    let digits: String = raw.trim().chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

#[derive(Default)]
struct StepInput {
    down: bool,
    keys: [bool; 4],
    newest: Option<usize>,
    aim_ticks: u8,
    hint_ticks: u8,
}

impl StepInput {
    // A single tap may set both bits on different frames.
    fn press(&mut self, sprint: bool, dodge: bool) -> bool {
        let was_down = self.down;
        self.down = sprint || dodge;
        self.down && !was_down
    }

    fn advance(&mut self, allowed: bool, pressed: bool) {
        (self.aim_ticks, self.hint_ticks) = if !allowed {
            (0, 0)
        } else if pressed {
            // Keep virtual aim through startup. Only signal the selector for
            // the initial input and two following input samples.
            (12, 3)
        } else {
            (self.aim_ticks.saturating_sub(1), self.hint_ticks.saturating_sub(1))
        };
    }

    // Only step selection needs rollover priority. Walking and combo inputs
    // continue to use the original keyboard and analog values.
    fn keyboard(&mut self, keys: [bool; 4]) -> (f32, f32) {
        let mut fresh = (0..4).filter(|&i| keys[i] && !self.keys[i]);
        if let Some(i) = fresh.next() {
            self.newest = fresh.next().is_none().then_some(i);
        } else {
            self.newest = self.newest.filter(|&i| keys[i]);
        }
        self.keys = keys;
        if let Some(i) = self.newest {
            return [(0., 1.), (1., 0.), (0., -1.), (-1., 0.)][i];
        }
        let [w, d, s, a] = keys.map(i8::from);
        ((d - a) as f32, (w - s) as f32)
    }
}

// Channels 23/24 without 22 carry direction only. Never generate a dodge
// request or combine with the Ashina trigger (22 + 23/24).
fn ground_step_hint(action: u64, x: f32, y: f32) -> u64 {
    const LEFT: u64 = 1 << 23;
    const RIGHT: u64 = 1 << 24;
    if action & ((1 << 22) | LEFT | RIGHT) != 0 || (x == 0. && y == 0.) {
        return 0;
    }
    if y < 0. && -y >= x.abs() {
        LEFT | RIGHT
    } else if x.abs() >= y.abs() {
        if x < 0. { LEFT } else { RIGHT }
    } else {
        0
    }
}

fn movement_wanted(cfg: RealignCfg, direction: bool, busy: bool) -> bool {
    cfg.moving && direction && !busy
}

// Check for competing actions separately because combo handling may strip ATTACK.
pub(crate) fn plain_attack_input(bits: u64) -> bool {
    bits & (BLOCK | USE_PROSTHETIC | JUMP | SPRINT | action::DODGE | CROUCH | GRAPPLE | INTERACT) == 0
}

fn attack_turn_requested(wanted: bool, pressed: bool, final_action: u64) -> bool {
    wanted && pressed && final_action & ATTACK != 0
}

/// Decide whether this tick should keep the facing on the camera.
///
/// Priority: a direction input always wins; guarding is governed only by the
/// guard switch and bypasses the post-movement cooldown; every other situation
/// is blocked while the cooldown runs.
fn realign_wanted(cfg: RealignCfg, moving: bool, blocking: bool, action: bool, sprinting: bool, cooldown: u16) -> bool {
    if moving {
        return false;
    }
    if blocking {
        return cfg.guard;
    }
    if cooldown > 0 {
        return false;
    }
    if action {
        return cfg.action;
    }
    if sprinting {
        return cfg.sprint;
    }
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RealignSwitch {
    Guard, Movement, Sprint, Attack,
}

impl RealignSwitch {
    pub(crate) fn parse(key: &str) -> Option<Self> {
        Some(match key {
            "防御回正" | "防御回正朝向" | "防御朝向回正" | "deflect realign" | "deflect realign enabled" | "pre-turn w" => Self::Guard,
            "移动回正" | "移动回正朝向" | "movement realign" => Self::Movement,
            "冲刺回正" | "冲刺回正朝向" | "sprint realign" | "sprint realign enabled" => Self::Sprint,
            "攻击回正" | "攻击回正朝向" | "action realign" | "attack realign" => Self::Attack,
            _ => return None,
        })
    }

    pub(crate) fn field(self, cfg: &mut RealignCfg) -> &mut bool {
        match self {
            Self::Guard => &mut cfg.guard,
            Self::Movement => &mut cfg.moving,
            Self::Sprint => &mut cfg.sprint,
            Self::Attack => &mut cfg.action,
        }
    }
}

pub(crate) fn split_cfg_key_value(line: &str) -> Option<(&str, &str)> {
    let body = line.trim_start_matches('\u{feff}').trim().trim_start_matches('#').trim();
    body.split_once([':', '：'])
}

fn parse_cfg_bool(raw: &str) -> bool {
    let value = raw.trim().to_ascii_lowercase();
    matches!(value.as_str(), "1" | "开" | "on" | "true" | "yes" | "是") || value.starts_with('开')
}

//----------------------------------------------------------------------------
//
//  Wrappers of functions from the original game
//
//----------------------------------------------------------------------------

#[cfg(test)]
mod availability_tests {
    use super::*;
    use crate::action::DODGE;
    use crate::input::pack_tokens;

    fn key(tokens: &[ArtToken]) -> u16 {
        pack_tokens(tokens)
    }

    #[test]
    fn forward_combo_survives_missed_hook_events() {
        use crate::{frame::Frames, input::ComboWindow};
        let mut combo = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        let mut directions = DirectionBuffer::new();
        // Repeat W + block with the hook stuck up, then stuck down.
        // Each repeat needs a fresh press edge and a held W on the next frame.
        for hook in [false, false, true, true] {
            for (polled, block) in [(true, false), (true, true), (false, false)] {
                let w = forward_down(polled, hook, false);
                let (up, right, down, left) = directions.update(None, w, false, false, false);
                combo.tick(up, right, down, left, block, false, false, false, false, false, false);
                assert_eq!(
                    combo.take_completed_combo(),
                    block.then_some(ArtCombo::pair(ArtToken::Up, ArtToken::Block))
                );
            }
        }
    }

    #[test]
    fn preturn_filters_only_the_synthetic_forward_press() {
        assert!(!forward_down(true, false, true));
        assert!(forward_down(true, true, true));
        assert!(forward_down(false, true, true));
        assert!(!forward_down(false, true, false));
    }

    #[test]
    fn innate_sidestep_uses_normal_schemes_without_inventory_or_equipping() {
        use crate::bindings::{KeyToken, UiBindings};
        let mut config = Config::default();
        let mut ui = UiBindings::default();
        ui.upsert(
            Release::Sidestep(StepSide::Left).uid(),
            vec![
                vec![KeyToken::Left, KeyToken::Interact],
                vec![KeyToken::Block, KeyToken::Right, KeyToken::Jump],
            ],
        );
        ui.upsert(
            Release::Sidestep(StepSide::Right).uid(),
            vec![vec![KeyToken::Right, KeyToken::Attack]],
        );
        bindings::apply_to_config(&mut config, &ui).unwrap();
        assert!(collect_availability_uids(&config).is_empty());
        filter_config_by_availability_with(&mut config, |_| panic!("inventory lookup"));
        for combo in [
            key(&[ArtToken::Left, ArtToken::Interact]),
            key(&[ArtToken::Block, ArtToken::Right, ArtToken::Jump]),
        ] {
            assert_eq!(config.resolve(combo), Some(Release::Sidestep(StepSide::Left)));
        }
        assert_eq!(
            config.resolve(key(&[ArtToken::Right, ArtToken::Attack])),
            Some(Release::Sidestep(StepSide::Right))
        );
    }

    #[test]
    fn sidestep_pulses_once_and_leaves_unbound_steps_alone() {
        let mut suppressed = 0;
        let mut action = SPRINT | DODGE;
        apply_sidestep(&mut action, &mut suppressed, None);
        assert_eq!(action, SPRINT | DODGE);
        let combo = ArtCombo::pair(ArtToken::Left, ArtToken::Interact);
        action = INTERACT;
        apply_sidestep(&mut action, &mut suppressed, Some((StepSide::Left, combo)));
        assert_eq!(action, (1 << 22) | (1 << 23));
        action = INTERACT;
        apply_sidestep(&mut action, &mut suppressed, Some((StepSide::Right, combo)));
        assert_eq!(action, (1 << 22) | (1 << 24));
        for (raw, expected) in [(INTERACT, 0), (DODGE, DODGE), (INTERACT, INTERACT)] {
            action = raw;
            apply_sidestep(&mut action, &mut suppressed, None);
            assert_eq!(action, expected);
        }
    }

    #[test]
    fn unavailable_arts_and_tools_are_filtered_and_arts_fall_back() {
        let mut config = Config::default();
        let fallback_combo = key(&[ArtToken::Block, ArtToken::Attack]);
        let missing_combo = key(&[ArtToken::Interact, ArtToken::Attack]);
        let tool_combo = key(&[ArtToken::Up, ArtToken::ProstheticUse]);

        config.bind(fallback_combo, Release::Art(ICHIMONJI_DOUBLE));
        config.bind(missing_combo, Release::Art(PRAYING_STRIKES_EXORCISM));
        config.bind(tool_combo, Release::Tool(78300));
        config.tool_on_t = Some(70500);
        config.tool_on_q = Some(70400);
        config.tool_multi_lock_secs.insert(78300, 0.5);
        config.tool_multi_lock_secs.insert(70500, 0.5);

        let available = [ICHIMONJI, 78300, 70400];
        filter_config_by_availability_with(&mut config, |uid| available.contains(&uid));

        assert_eq!(config.resolve(fallback_combo), Some(Release::Art(ICHIMONJI)));
        assert_eq!(config.resolve(missing_combo), None);
        assert_eq!(config.resolve(tool_combo), Some(Release::Tool(78300)));
        assert_eq!(config.tool_on_t, None);
        assert_eq!(config.tool_on_q, Some(70400));
        assert_eq!(config.tool_multi_lock_secs.len(), 1);
        assert!(config.tool_multi_lock_secs.contains_key(&78300));
    }

    #[test]
    fn available_upgraded_art_keeps_upgraded_uid() {
        let mut config = Config::default();
        let combo = key(&[ArtToken::Block, ArtToken::Attack]);
        config.bind(combo, Release::Art(ICHIMONJI_DOUBLE));

        filter_config_by_availability_with(&mut config, |uid| uid == ICHIMONJI_DOUBLE || uid == ICHIMONJI);

        assert_eq!(config.resolve(combo), Some(Release::Art(ICHIMONJI_DOUBLE)));
    }

    #[test]
    fn unavailable_bag_retries_even_when_the_same_address_returns() {
        let mut cache = Availability::default();
        let now = Instant::now();
        let key = AvailabilityKey {
            owner: game::PlayerKey {
                character: 1,
                data: 2,
                module: 3,
            },
            base: 4,
            menu: 5,
        };
        assert!(cache.commit(key, now, vec![7100]));
        assert_eq!(cache.due(None, now), None);
        assert_eq!(cache.due(Some(key), now), Some(key));
        assert!(cache.commit(key, now, vec![]));
        assert_eq!(cache.due(Some(key), now), None);
        let later = now + Duration::from_secs(1);
        assert_eq!(cache.due(Some(key), later), Some(key));
        assert!(cache.commit(key, later, vec![5300]));
        assert_eq!(cache.due(Some(key), later + Duration::from_secs(5)), None);
        let menu = AvailabilityKey { menu: 6, ..key };
        assert_eq!(cache.due(Some(menu), later), Some(menu));
        assert_eq!(cache.due(None, later), None);
        assert_eq!(cache.due(Some(menu), later), Some(menu));
    }

    #[test]
    fn availability_uid_cache_is_sorted_and_deduplicated() {
        let mut config = Config::default();
        config.bind(key(&[ArtToken::Block, ArtToken::Attack]), Release::Art(7100));
        config.bind(
            key(&[ArtToken::Interact, ArtToken::ProstheticUse]),
            Release::Tool(78300),
        );
        config.tool_on_t = Some(70500);
        config.tool_on_q = Some(70500);

        let uids = collect_availability_uids(&config);
        assert!(uids.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(uids.iter().filter(|&&uid| uid == 70500).count(), 1);
        assert_eq!(uids, vec![ICHIMONJI, 7100, 70500, 78300]);
    }

    #[test]
    fn three_key_tool_availability_is_filtered_and_collected() {
        let mut config = Config::default();
        let combo = key(&[ArtToken::Up, ArtToken::Right, ArtToken::ProstheticUse]);
        config.bind(combo, Release::Tool(75300));
        assert!(collect_availability_uids(&config).contains(&75300));

        filter_config_by_availability_with(&mut config, |uid| uid != 75300);
        assert!(config.combos.is_empty());
    }

    #[test]
    fn sprint_combo_mask_also_suppresses_native_dodge() {
        let combo = ArtCombo::pair(ArtToken::Block, ArtToken::Sprint);
        assert_eq!(combo_action_mask(combo), BLOCK | SPRINT | DODGE);

        let combo = ArtCombo::pair(ArtToken::Block, ArtToken::Jump);
        assert_eq!(combo_action_mask(combo), BLOCK | JUMP);

        let combo = ArtCombo::pair(ArtToken::Block, ArtToken::Crouch);
        assert_eq!(combo_action_mask(combo), BLOCK | CROUCH);
    }

    #[test]
    fn realign_switches_default_off_and_support_both_languages() {
        for text in ["", include_str!("../res/battle_instinct.cfg"), include_str!("../res/battle_instinct_zh.cfg")] {
            let cfg = realign_cfg_from_text(text);
            assert!(!cfg.moving && !cfg.guard && !cfg.sprint && !cfg.action);
            assert_eq!(cfg.cooldown, DEFAULT_REALIGN_COOLDOWN);
        }
        for text in [
            "移动回正: 开\n防御回正: 开\n冲刺回正: 开\n攻击回正: 开",
            "movement realign: on\ndeflect realign: on\nsprint realign: on\naction realign: on",
        ] {
            let cfg = realign_cfg_from_text(text);
            assert!(cfg.moving && cfg.guard && cfg.sprint && cfg.action);
        }

        let cfg = realign_cfg_from_text("deflect realign: off\n冲刺回正: 关");
        assert!(!cfg.guard, "deflect realign: off must disable the guard realign");
        assert!(!cfg.sprint, "冲刺回正: 关 must disable the sprint realign");
        assert!(!cfg.action, "untouched switches keep their default");

        // Cooldown is a frame count, with an optional unit word.
        assert_eq!(realign_cfg_from_text("").cooldown, DEFAULT_REALIGN_COOLDOWN);
        assert_eq!(realign_cfg_from_text("回正冷却: 30").cooldown, 30);
        assert_eq!(realign_cfg_from_text("回正冷却：30帧").cooldown, 30);
        assert_eq!(realign_cfg_from_text("realign cooldown: 12").cooldown, 12);
        assert_eq!(
            realign_cfg_from_text("realign cooldown: abc").cooldown,
            DEFAULT_REALIGN_COOLDOWN
        );
        assert_eq!(realign_cfg_from_text("回正冷却: 9999").cooldown, MAX_REALIGN_COOLDOWN);
    }

    #[test]
    fn rapid_steps_follow_the_last_pressed_key() {
        let mut step = StepInput::default();
        assert_eq!(step.keyboard([false,false,false,true]), (-1.,0.));
        assert_eq!(step.keyboard([false,true,false,true]), (1.,0.));
        assert_eq!(step.keyboard([false,true,false,true]), (1.,0.));
        assert_eq!(step.keyboard([false,true,true,false]), (0.,-1.));
        assert_eq!(step.keyboard([true,false,true,false]), (0.,1.));
        assert_eq!(step.keyboard([false,false,false,false]), (0.,0.));
    }

    #[test]
    fn step_press_and_hint_do_not_repeat_on_sprint_hold() {
        let mut step = StepInput::default();
        assert!(step.press(true, false));
        step.advance(true, true);
        assert!(!step.press(true, true));
        for _ in 0..3 {
            assert!(!step.press(true, false));
            step.advance(true, false);
        }
        assert_eq!((step.aim_ticks, step.hint_ticks), (9, 0));
        assert!(!step.press(false, false));
        assert!(step.press(false, true));
        step.advance(true, true);
        assert_eq!((step.aim_ticks, step.hint_ticks), (12, 3));
        step.advance(false, false);
        assert_eq!((step.aim_ticks, step.hint_ticks), (0, 0));
    }

    #[test]
    fn ground_steps_keep_native_dodge_and_never_request_ashina() {
        for (x, y, expected) in [(-1.,0.,1), (1.,0.,2), (0.,-1.,3), (0.,1.,0), (0.,0.,0), (-0.8,0.2,1)] {
            assert_eq!(ground_step_hint(SPRINT, x, y), expected << 23);
            assert_eq!(ground_step_hint(1 << 22, x, y), 0);
        }
    }

    #[test]
    fn movement_is_opt_in_and_yields_to_actions() {
        assert!(!movement_wanted(realign_cfg_from_text(include_str!("../res/battle_instinct_zh.cfg")), true, false));
        let cfg = realign_cfg_from_text("移动回正：开");
        assert!(movement_wanted(cfg, true, false));
        assert!(!movement_wanted(cfg, false, false));
        assert!(!movement_wanted(cfg, true, true));
        assert!(!movement_wanted(realign_cfg_from_text("移动回正: 关"), true, false));
    }

    #[test]
    fn attack_turn_requires_an_accepted_edge_and_no_direction_or_cooldown() {
        assert!(plain_attack_input(ATTACK));
        for other in [BLOCK, USE_PROSTHETIC, JUMP, SPRINT, action::DODGE, CROUCH, GRAPPLE, INTERACT] {
            assert!(!plain_attack_input(ATTACK | other));
        }
        let cfg = realign_cfg_from_text("移动回正: 关\n攻击回正: 开");
        let allowed = |moving, cooldown| realign_wanted(cfg, moving, false, true, false, cooldown);
        assert!(attack_turn_requested(allowed(false, 0), true, ATTACK));
        assert!(!attack_turn_requested(allowed(true, 0), true, ATTACK));
        assert!(!attack_turn_requested(allowed(false, 1), true, ATTACK));
        assert!(!attack_turn_requested(allowed(false, 0), false, ATTACK));
        assert!(!attack_turn_requested(allowed(false, 0), true, 0));
    }

    #[test]
    fn realign_gating_follows_move_cooldown_and_guard() {
        // The gating tests need every switch on, independent of the defaults.
        let all = RealignCfg {
            guard: true,
            sprint: true,
            action: true,
            ..RealignCfg::default()
        };
        // Walking always cancels, whatever the switches say.
        assert!(!realign_wanted(all, true, true, true, true, 0));
        // Without an action, even an expired cooldown must never turn the player.
        assert!(!realign_wanted(all, false, false, false, false, 60));
        assert!(!realign_wanted(all, false, false, false, false, 1));
        assert!(!realign_wanted(all, false, false, false, false, 0));
        // Guard bypasses the cooldown, but only when the guard switch is on.
        assert!(realign_wanted(all, false, true, false, false, 60));
        let no_guard = RealignCfg { guard: false, ..all };
        assert!(!realign_wanted(no_guard, false, true, false, false, 60));
        assert!(!realign_wanted(no_guard, false, true, false, false, 0));
        // The other switches still gate their own situations after the cooldown.
        let guard_only = RealignCfg {
            guard: true,
            sprint: false,
            action: false,
            ..all
        };
        assert!(!realign_wanted(guard_only, false, false, true, false, 0));
        assert!(!realign_wanted(guard_only, false, false, false, true, 0));
        assert!(!realign_wanted(guard_only, false, false, false, false, 0));
    }
}
