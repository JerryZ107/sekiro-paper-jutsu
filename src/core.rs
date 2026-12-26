use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::{
    action::{self, ATTACK, BLOCK, CROUCH, GRAPPLE, INTERACT, JUMP, SPRINT, USE_PROSTHETIC, VANILLA_ART_INPUT},
    bindings,
    config::{Config, Release, StepSide, ToolTail},
    device::{Gamepad, KeyHoldTracker, is_key_down},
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

const DEFAULT_REALIGN_COOLDOWN: u16 = 45;
const MAX_REALIGN_COOLDOWN: u16 = 600;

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
    realign: RealignCfg,
    realign_cooldown: u16,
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
    }

    /// Gameplay processing is paused (menu/overlay): stop forcing the pseudo
    /// lock so the next gameplay frame re-arms it from the current switch.
    pub fn pause_facing(&mut self) {
        crate::features::facing_probe::pseudo_lock::set_enabled(false);
    }

    pub fn process_input(&mut self, input_handler: &mut game::InputHandler) {
        if let Some(next) = crate::realign_menu::current(self.realign) {
            self.realign = next;
        }
        crate::features::facing_probe::pseudo_lock::set_enabled(self.realign.camera_lock);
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

        let original_action = input_handler.action;
        /***** keystates *****/
        let w_down = is_key_down(VK_W);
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
            log::debug!("COMBO_UP w={w_down}");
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

        if crate::features::facing_probe::pseudo_lock::virtual_active() {
            input_handler.action = mark_virtual_action(input_handler.action);
        }

        // Require both the physical action and its surviving game bit. Combo
        // suppression and injected combat-art blocks must not trigger a turn.
        let moving = w_down || a_down || s_down || d_down
            || stick.is_some_and(|(x, y)| x.abs() > 0.15 || y.abs() > 0.15);
        if self.realign.should_turn(
            &mut self.realign_cooldown,
            moving,
            original_action,
            input_handler.action,
        ) {
            crate::features::facing_probe::turn_if_unlocked();
        }
    }
}

// The HKS reads this continuously so buffered requests see the current lock
// mode even after the jump/dodge button has been released.
fn mark_virtual_action(action: u64) -> u64 {
    if action & (7 << 22) == 0 { action | (1 << 23) } else { action }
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
    pub camera_lock: bool,
    /// Blocking / deflecting.
    pub guard: bool,
    /// Sprint key held without a direction.
    pub sprint: bool,
    /// Frames the realign stays cancelled after a direction input.
    pub cooldown: u16,
}

impl Default for RealignCfg {
    fn default() -> Self {
        Self {
            guard: false,
            camera_lock: false,
            sprint: false,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RealignSwitch {
    CameraLock, Guard, Sprint,
}

impl RealignSwitch {
    pub(crate) fn parse(key: &str) -> Option<Self> {
        Some(match key {
            "防御回正" | "防御回正朝向" | "防御朝向回正" | "deflect realign" | "deflect realign enabled" | "pre-turn w" => Self::Guard,
            "锁定视角朝向" | "视角锁定朝向" | "镜头朝向锁定" | "lock camera facing"
            | "lock camera facing enabled" | "camera lock" | "pseudo lock" => Self::CameraLock,
            "冲刺回正" | "冲刺回正朝向" | "sprint realign" | "sprint realign enabled" => Self::Sprint,
            _ => return None,
        })
    }

    pub(crate) fn field(self, cfg: &mut RealignCfg) -> &mut bool {
        match self {
            Self::Guard => &mut cfg.guard,
            Self::CameraLock => &mut cfg.camera_lock,
            Self::Sprint => &mut cfg.sprint,
        }
    }
}

impl RealignCfg {
    fn should_turn(self, cooldown: &mut u16, moving: bool, original: u64, effective: u64) -> bool {
        if moving {
            *cooldown = self.cooldown;
            return false;
        }
        *cooldown = cooldown.saturating_sub(1);
        if (original | effective) & (ATTACK | USE_PROSTHETIC) != 0 {
            return false;
        }
        let held = original & effective;
        if held & BLOCK != 0 {
            return self.guard;
        }
        self.sprint && held & SPRINT != 0 && *cooldown == 0
    }
}

pub(crate) fn split_cfg_key_value(line: &str) -> Option<(&str, &str)> {
    let body = line.trim_start_matches('\u{feff}').trim().trim_start_matches('#').trim();
    body.split_once([':', '：'])
}

fn parse_cfg_bool(raw: &str) -> bool {
    let value = raw.split(['#', ';']).next().unwrap_or_default().trim().to_ascii_lowercase();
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
    fn forward_combo_survives_repeated_polled_w() {
        use crate::{frame::Frames, input::ComboWindow};
        let mut combo = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        let mut directions = DirectionBuffer::new();
        // Repeat W + block. Each repeat needs a fresh press edge and a held W.
        for _ in 0..2 {
            for (w, block) in [(true, false), (true, true), (false, false)] {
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
    fn virtual_marker_does_not_change_ashina_or_action_bits() {
        for input in [0, JUMP, SPRINT, DODGE, ATTACK] {
            assert_eq!(mark_virtual_action(input), input | (1 << 23));
            for mask in 1..8 {
                let occupied = input | (mask << 22);
                assert_eq!(mark_virtual_action(occupied), occupied);
            }
        }
    }

    #[test]
    fn facing_switches_are_independent() {
        for text in ["", include_str!("../res/battle_instinct.cfg"), include_str!("../res/battle_instinct_zh.cfg"),
                     "移动回正朝向: 开\n攻击回正朝向: 开\nmovement realign: on\naction realign: on"] {
            assert_eq!(realign_cfg_from_text(text), RealignCfg::default());
        }
        for mask in 0..8 {
            let cfg = RealignCfg { camera_lock: mask & 1 != 0, guard: mask & 2 != 0,
                                   sprint: mask & 4 != 0, ..Default::default() };
            let text = format!("lock camera facing: {} # note\ndeflect realign: {}\nsprint realign: {}",
                               cfg.camera_lock, cfg.guard, cfg.sprint);
            assert_eq!(realign_cfg_from_text(&text), cfg);
            assert_eq!(cfg.should_turn(&mut 0, false, BLOCK, BLOCK), cfg.guard);
            assert_eq!(cfg.should_turn(&mut 0, false, SPRINT, SPRINT), cfg.sprint);
            assert!(!cfg.should_turn(&mut 0, false, 0, 0));
            assert!(!cfg.should_turn(&mut 0, false, 0, BLOCK));
            assert!(!cfg.should_turn(&mut 0, false, SPRINT, 0));
            assert!(!cfg.should_turn(&mut 0, false, SPRINT | USE_PROSTHETIC, SPRINT));
            assert!(!cfg.should_turn(&mut 0, true, BLOCK | SPRINT, BLOCK | SPRINT));
            assert!(!cfg.should_turn(&mut 0, false, BLOCK | SPRINT, BLOCK | SPRINT | ATTACK));
        }
    }

    #[test]
    fn movement_delays_sprint_but_not_guard() {
        let cfg = realign_cfg_from_text("防御回正朝向: 开\n冲刺回正朝向: 开\n回正冷却: 3帧");
        assert!(!cfg.camera_lock);
        let mut left = 0;
        assert!(!cfg.should_turn(&mut left, true, SPRINT, SPRINT));
        assert!(cfg.should_turn(&mut left, false, BLOCK, BLOCK));
        assert!(!cfg.should_turn(&mut left, false, SPRINT, SPRINT));
        assert!(cfg.should_turn(&mut left, false, SPRINT, SPRINT));
    }
}
