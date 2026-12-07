use crate::{
    action::{ATTACK, BLOCK, CROUCH, DODGE, GRAPPLE, INTERACT, JUMP, SPRINT, SWITCH_PROSTHETIC, USE_PROSTHETIC},
    frame::Frames,
    game::InputHandler,
};

//----------------------------------------------------------------------------
//
//  Combat-art tokens: directions + mouse r/l + interact e + grapple f
//
//----------------------------------------------------------------------------

/// Unified combo tokens: `r` = mouse right = block, `l` = mouse left = attack,
/// `e` = interact, `f` = grapple/hook, `q` = switch prosthetic, `t` = use
/// prosthetic. Combat-art bindings only use the first eleven; prosthetic
/// bindings may also end on `q`/`t`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ArtToken {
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
    ProstheticSwitch,
    ProstheticUse,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ArtCombo {
    first: Option<ArtToken>,
    second: Option<ArtToken>,
    third: Option<ArtToken>,
}

impl ArtCombo {
    #[cfg(test)]
    pub const fn empty() -> ArtCombo {
        ArtCombo {
            first: None,
            second: None,
            third: None,
        }
    }

    #[cfg(test)]
    pub const fn pair(a: ArtToken, b: ArtToken) -> ArtCombo {
        ArtCombo {
            first: Some(a),
            second: Some(b),
            third: None,
        }
    }

    #[cfg(test)]
    pub const fn triple(a: ArtToken, b: ArtToken, c: ArtToken) -> ArtCombo {
        ArtCombo {
            first: Some(a),
            second: Some(b),
            third: Some(c),
        }
    }

    pub fn first(self) -> Option<ArtToken> {
        self.first
    }

    pub fn second(self) -> Option<ArtToken> {
        self.second
    }

    pub fn third(self) -> Option<ArtToken> {
        self.third
    }

    /// Last configured token; this is the key held for sustained art fire.
    pub fn last(self) -> Option<ArtToken> {
        self.third.or(self.second).or(self.first)
    }

    #[allow(dead_code)]
    pub fn len(self) -> usize {
        usize::from(self.first.is_some()) + usize::from(self.second.is_some()) + usize::from(self.third.is_some())
    }

    /// Rebuild a combo from a packed key ([`pack_tokens`]). The key is
    /// right-aligned, so a missing high nibble means a shorter combo.
    pub fn from_packed(key: u16) -> ArtCombo {
        let a = ((key >> 8) & 0xF) as u8;
        let b = ((key >> 4) & 0xF) as u8;
        let c = (key & 0xF) as u8;
        let (first, second, third) = if a != 0 {
            (a, b, c)
        } else if b != 0 {
            (b, c, 0)
        } else {
            (c, 0, 0)
        };
        ArtCombo {
            first: ArtToken::from_index(first),
            second: ArtToken::from_index(second),
            third: ArtToken::from_index(third),
        }
    }

    pub fn is_rl(self) -> bool {
        matches!(
            (self.first, self.second, self.third),
            (Some(ArtToken::Block), Some(ArtToken::Attack), None)
        )
    }
}

impl ArtToken {
    /// Edge-processing order within one frame: directions first, then the
    /// action tokens (`r` before `e`/`l`, so same-frame `rl` stays `r`→`l`),
    /// and `q`/`t` last.
    pub const ALL: [ArtToken; 13] = [
        ArtToken::Up,
        ArtToken::Right,
        ArtToken::Down,
        ArtToken::Left,
        ArtToken::Block,
        ArtToken::Interact,
        ArtToken::Grapple,
        ArtToken::Jump,
        ArtToken::Sprint,
        ArtToken::Crouch,
        ArtToken::Attack,
        ArtToken::ProstheticSwitch,
        ArtToken::ProstheticUse,
    ];

    #[inline(always)]
    pub const fn index(self) -> u8 {
        match self {
            ArtToken::Up => 1,
            ArtToken::Right => 2,
            ArtToken::Down => 3,
            ArtToken::Left => 4,
            ArtToken::Block => 5,
            ArtToken::Interact => 6,
            ArtToken::Grapple => 7,
            ArtToken::Jump => 8,
            ArtToken::Sprint => 9,
            ArtToken::Crouch => 10,
            ArtToken::Attack => 11,
            ArtToken::ProstheticSwitch => 12,
            ArtToken::ProstheticUse => 13,
        }
    }

    /// Inverse of [`ArtToken::index`]; `0` is the empty history nibble.
    #[inline(always)]
    pub const fn from_index(index: u8) -> Option<ArtToken> {
        Some(match index {
            1 => ArtToken::Up,
            2 => ArtToken::Right,
            3 => ArtToken::Down,
            4 => ArtToken::Left,
            5 => ArtToken::Block,
            6 => ArtToken::Interact,
            7 => ArtToken::Grapple,
            8 => ArtToken::Jump,
            9 => ArtToken::Sprint,
            10 => ArtToken::Crouch,
            11 => ArtToken::Attack,
            12 => ArtToken::ProstheticSwitch,
            13 => ArtToken::ProstheticUse,
            _ => return None,
        })
    }

    #[inline(always)]
    pub const fn bit(self) -> u16 {
        match self {
            ArtToken::Up => 1 << 0,
            ArtToken::Right => 1 << 1,
            ArtToken::Down => 1 << 2,
            ArtToken::Left => 1 << 3,
            ArtToken::Block => 1 << 4,
            ArtToken::Interact => 1 << 5,
            ArtToken::Grapple => 1 << 6,
            ArtToken::Jump => 1 << 7,
            ArtToken::Sprint => 1 << 8,
            ArtToken::Crouch => 1 << 9,
            ArtToken::Attack => 1 << 10,
            ArtToken::ProstheticSwitch => 1 << 11,
            ArtToken::ProstheticUse => 1 << 12,
        }
    }
}

/// Pack 1..=3 tokens right-aligned into 4-bit nibbles; the newest token is
/// always the low nibble (`key & 0xF`). Leading tokens that are absent stay 0,
/// so 1-key (1..=13), 2-key (0x10..=0xDF) and 3-key (0x100..=0xDFF) values can
/// never collide.
#[inline(always)]
pub fn pack_tokens(tokens: &[ArtToken]) -> u16 {
    let mut key = 0u16;
    for token in tokens.iter().take(3) {
        key = (key << 4) | token.index() as u16;
    }
    key
}

/// One frame of action state, derived exactly once from the physical directions
/// and the game's action bitfield. Combat-art and prosthetic state machines both
/// consume this object, so edge tracking is no longer duplicated.
#[derive(Clone, Copy, Debug, Default)]
pub struct ActionFrame {
    held: u16,
    last_held: u16,
    pressed: u16,
    released: u16,
    use_prosthetic: bool,
    use_prosthetic_pressed: bool,
    last_use_prosthetic: bool,
    switch_prosthetic: bool,
    switch_prosthetic_pressed: bool,
    last_switch_prosthetic: bool,
    dodging: bool,
}

impl ActionFrame {
    pub fn update(&mut self, input: &InputHandler, up: bool, right: bool, down: bool, left: bool, crouch_held: bool) {
        let action = input.action;
        let mut held = 0u16;
        if up {
            held |= ArtToken::Up.bit();
        }
        if right {
            held |= ArtToken::Right.bit();
        }
        if down {
            held |= ArtToken::Down.bit();
        }
        if left {
            held |= ArtToken::Left.bit();
        }
        if action & BLOCK != 0 {
            held |= ArtToken::Block.bit();
        }
        if action & ATTACK != 0 {
            held |= ArtToken::Attack.bit();
        }
        if action & INTERACT != 0 {
            held |= ArtToken::Interact.bit();
        }
        if action & GRAPPLE != 0 {
            held |= ArtToken::Grapple.bit();
        }
        if action & JUMP != 0 {
            held |= ArtToken::Jump.bit();
        }
        if action & SPRINT != 0 {
            held |= ArtToken::Sprint.bit();
        }
        if action & CROUCH != 0 || crouch_held {
            held |= ArtToken::Crouch.bit();
        }
        // Prosthetic keys join the same unified token space so a single matcher
        // can fire `↑q`-style bindings and bare `q`/`t`.
        if action & SWITCH_PROSTHETIC != 0 {
            held |= ArtToken::ProstheticSwitch.bit();
        }
        if action & USE_PROSTHETIC != 0 {
            held |= ArtToken::ProstheticUse.bit();
        }

        self.last_held = self.held;
        self.held = held;
        self.pressed = held & !self.last_held;
        self.released = self.last_held & !held;

        self.last_use_prosthetic = self.use_prosthetic;
        self.use_prosthetic = action & USE_PROSTHETIC != 0;
        self.use_prosthetic_pressed = self.use_prosthetic && !self.last_use_prosthetic;

        self.last_switch_prosthetic = self.switch_prosthetic;
        self.switch_prosthetic = action & SWITCH_PROSTHETIC != 0;
        self.switch_prosthetic_pressed = self.switch_prosthetic && !self.last_switch_prosthetic;

        self.dodging = action & DODGE != 0;
    }

    #[inline(always)]
    pub fn held(self, token: ArtToken) -> bool {
        self.held & token.bit() != 0
    }

    #[inline(always)]
    pub fn pressed(self, token: ArtToken) -> bool {
        self.pressed & token.bit() != 0
    }

    #[inline(always)]
    pub fn use_prosthetic(self) -> bool {
        self.use_prosthetic
    }

    #[inline(always)]
    pub fn use_prosthetic_pressed(self) -> bool {
        self.use_prosthetic_pressed
    }

    #[inline(always)]
    pub fn switch_prosthetic(self) -> bool {
        self.switch_prosthetic
    }

    #[inline(always)]
    pub fn dodging(self) -> bool {
        self.dodging
    }

    #[inline(always)]
    pub fn held_mask(self) -> u16 {
        self.held
    }

    #[cfg(test)]
    pub(crate) fn from_held_for_test(held: u16, last_held: u16) -> Self {
        Self {
            held,
            last_held,
            pressed: held & !last_held,
            released: last_held & !held,
            ..Self::default()
        }
    }

    /// Test-only: drive the prosthetic key booleans, which normally come from
    /// the game's action bits in [`ActionFrame::update`].
    #[cfg(test)]
    pub(crate) fn with_prosthetic_keys_for_test(mut self, switch: bool, use_prosthetic: bool) -> Self {
        self.switch_prosthetic = switch;
        self.use_prosthetic = use_prosthetic;
        self
    }
}

// Joystick ergonomics, borrowed from dec32/sekiro-battle-instinct's InputBuffer:
// square neutral zone, easier opposite-direction bounces, harder rotations.
const COMMON_THRESHOLD: f32 = 0.85;
const ROTATE_THRESHOLD: f32 = 0.9;
const BOUNCE_THRESHOLD: f32 = 0.4;

#[derive(Clone, Copy, Debug, Default)]
pub struct DirectionBuffer {
    last: Option<ArtToken>,
    neutral: bool,
}

impl DirectionBuffer {
    pub const fn new() -> Self {
        Self {
            last: None,
            neutral: true,
        }
    }

    /// Convert the raw left stick into at most one directional token, using
    /// hysteresis so small stick drift does not create a new edge every frame.
    /// The stick only wins a frame when it is actually deflected past its
    /// threshold; a centered or drifting stick falls through to the keyboard,
    /// so a connected gamepad no longer swallows WASD direction edges (and
    /// keyboard-only play keeps working when the pad is present).
    pub fn update(
        &mut self,
        stick: Option<(f32, f32)>,
        up: bool,
        right: bool,
        down: bool,
        left: bool,
    ) -> (bool, bool, bool, bool) {
        if let Some((x, y)) = stick {
            let abs_x = x.abs();
            let abs_y = y.abs();
            let distance = abs_x.max(abs_y);

            let direction = if abs_y >= abs_x {
                if y > 0.0 { ArtToken::Up } else { ArtToken::Down }
            } else if x > 0.0 {
                ArtToken::Right
            } else {
                ArtToken::Left
            };

            let threshold = match self.last {
                Some(last) if direction == last => COMMON_THRESHOLD,
                Some(last) if Some(direction) == opposite_direction(last) => BOUNCE_THRESHOLD,
                Some(_) => ROTATE_THRESHOLD,
                None => COMMON_THRESHOLD,
            };

            if distance >= threshold {
                if self.neutral || self.last != Some(direction) {
                    self.last = Some(direction);
                }
                self.neutral = false;
                return match direction {
                    ArtToken::Up => (true, false, false, false),
                    ArtToken::Right => (false, true, false, false),
                    ArtToken::Down => (false, false, true, false),
                    ArtToken::Left => (false, false, false, true),
                    _ => (up, right, down, left),
                };
            }

            self.neutral = true;
            return (up, right, down, left);
        }

        self.neutral = !(up || right || down || left);
        (up, right, down, left)
    }
}

fn opposite_direction(token: ArtToken) -> Option<ArtToken> {
    Some(match token {
        ArtToken::Up => ArtToken::Down,
        ArtToken::Right => ArtToken::Left,
        ArtToken::Down => ArtToken::Up,
        ArtToken::Left => ArtToken::Right,
        _ => return None,
    })
}

/// Decode a packed key into its tokens (oldest first, zero-padded) and length.
#[inline(always)]
pub fn unpack_tokens(key: u16) -> ([u8; 3], u8) {
    let a = ((key >> 8) & 0xF) as u8;
    let b = ((key >> 4) & 0xF) as u8;
    let c = (key & 0xF) as u8;
    if a != 0 {
        ([a, b, c], 3)
    } else if b != 0 {
        ([b, c, 0], 2)
    } else {
        ([c, 0, 0], 1)
    }
}

/// History depth; equals the longest supported binding (3 keys).
pub const COMBO_HISTORY: usize = 3;

/// Bit of one token nibble; nibble 0 means "empty" and has no bit.
#[inline(always)]
const fn nibble_bit(nibble: u16) -> u16 {
    if nibble == 0 { 0 } else { 1 << (nibble - 1) }
}

/// Passive three-key combo matcher.
///
/// The window stores only the raw key history (up to [`COMBO_HISTORY`] tokens
/// plus the frame each was pressed on); it keeps no matching-progress state
/// machine. Matching runs once per key edge and takes the longest contiguous
/// suffix that is bound, still has every upstream key held, and fits its
/// per-stage window.
///
/// Nothing expires per frame: [`ComboWindow::begin_frame`] only advances `now`,
/// and a stale entry simply stops matching once its age exceeds the window.
pub struct ComboWindow {
    /// Three steps x 4 bit; the newest token is the low nibble, 0 = empty.
    hist: u16,
    /// Press frame of every step; index 0 is the newest.
    stamp: [u16; COMBO_HISTORY],
    now: u16,
    len: u8,
    /// Current physical token bitmask, refreshed once per frame.
    held: u16,
    /// `l` pressed after `r` outside the configured rl window.
    late_rl_rejected: bool,
    /// First -> tail window, shared by every two-key binding.
    max_age_pair: Frames,
    /// First -> middle window, shared by every three-key binding.
    max_age_stage: Frames,
    /// Middle -> tail window, shared by every three-key binding.
    max_age_tail: Frames,
    /// Config-time mask: tokens that can start a 2+ key binding.
    prefix1: u16,
    /// Config-time mask over `(first, second)` of three-key bindings.
    prefix2: [u64; 3],
    #[cfg(test)]
    test_last_held: u16,
    #[cfg(test)]
    test_completed: Option<u16>,
}

impl ComboWindow {
    /// One nibble / two nibbles / three nibbles.
    const MASK: [u16; 4] = [0, 0x000F, 0x00FF, 0x0FFF];
    /// Packed `r` -> `l`.
    const RL_KEY: u16 = ((ArtToken::Block.index() as u16) << 4) | ArtToken::Attack.index() as u16;
    /// Number of distinct tokens, used to index the `(first, second)` bitmap.
    const TOKEN_SPAN: usize = 13;

    pub fn new(max_age_pair: Frames, max_age_stage: Frames, max_age_tail: Frames) -> ComboWindow {
        ComboWindow {
            hist: 0,
            stamp: [0; COMBO_HISTORY],
            now: 0,
            len: 0,
            held: 0,
            late_rl_rejected: false,
            max_age_pair,
            max_age_stage,
            max_age_tail,
            prefix1: 0,
            prefix2: [0; 3],
            #[cfg(test)]
            test_last_held: 0,
            #[cfg(test)]
            test_completed: None,
        }
    }

    /// Install the config-time pending masks. Rebuilt whenever the effective
    /// binding table changes (load, reload, availability filter).
    pub fn set_prefix_masks(&mut self, prefix1: u16, prefix2: [u64; 3]) {
        self.prefix1 = prefix1;
        self.prefix2 = prefix2;
    }

    /// Advance one tick and refresh the held mask. This is the only per-frame
    /// work in the window.
    pub fn begin_frame(&mut self, held: u16) {
        self.now = self.now.wrapping_add(1);
        self.held = held;
        #[cfg(test)]
        {
            self.test_completed = None;
        }
    }

    /// Record one key edge and try to complete a combo. Returns the packed key
    /// of the fired combo (3-key first, then 2-key, then a bare 1-key bind) or
    /// `None`; on `None` the history is kept so the key can start the next one.
    pub fn push_and_match<F>(&mut self, token: ArtToken, is_bound: F) -> Option<u16>
    where
        F: Fn(u16) -> bool,
    {
        self.push(token);
        if self.len >= 3 {
            let key = self.hist & Self::MASK[3];
            if is_bound(key) && self.chain_held(3) && self.windows_ok(3) {
                return self.fire(key);
            }
        }
        if self.len >= 2 {
            let key = self.hist & Self::MASK[2];
            if is_bound(key) && self.chain_held(2) {
                if self.windows_ok(2) {
                    return self.fire(key);
                }
                if key == Self::RL_KEY {
                    self.late_rl_rejected = true;
                }
            }
        }
        let key = self.hist & Self::MASK[1];
        if is_bound(key) {
            return self.fire(key);
        }
        None
    }

    fn push(&mut self, token: ArtToken) {
        self.hist = ((self.hist << 4) | token.index() as u16) & Self::MASK[3];
        self.stamp = [self.now, self.stamp[0], self.stamp[1]];
        self.len = (self.len + 1).min(COMBO_HISTORY as u8);
    }

    fn fire(&mut self, key: u16) -> Option<u16> {
        #[cfg(test)]
        {
            self.test_completed = Some(key);
        }
        self.hist = 0;
        self.len = 0;
        Some(key)
    }

    /// Every upstream key (`hist[1..len]`) must still be held when the tail is
    /// pressed. The tail itself is in `held` by definition of a press edge.
    fn chain_held(&self, len: u8) -> bool {
        let mut mask = 0u16;
        if len >= 3 {
            mask |= nibble_bit((self.hist >> 8) & 0xF);
        }
        if len >= 2 {
            mask |= nibble_bit((self.hist >> 4) & 0xF);
        }
        self.held & mask == mask
    }

    fn windows_ok(&self, len: u8) -> bool {
        match len {
            2 => self.gap(0, 1) <= self.max_age_pair.as_actual(),
            3 => self.gap(1, 2) <= self.max_age_stage.as_actual() && self.gap(0, 1) <= self.max_age_tail.as_actual(),
            _ => true,
        }
    }

    fn gap(&self, newer: usize, older: usize) -> u16 {
        self.stamp[newer].wrapping_sub(self.stamp[older])
    }

    fn age(&self, index: usize) -> u16 {
        self.now.wrapping_sub(self.stamp[index])
    }

    /// Test-friendly view of the last fired combo.
    #[cfg(test)]
    pub fn take_completed_combo(&mut self) -> Option<ArtCombo> {
        self.test_completed.take().map(ArtCombo::from_packed)
    }

    pub fn take_late_rl_rejected(&mut self) -> bool {
        let value = self.late_rl_rejected;
        self.late_rl_rejected = false;
        value
    }

    /// True while the newest key is the first key of some 2+ key binding and
    /// still inside its first-key window.
    #[cfg(test)]
    pub fn awaiting_second(&self) -> bool {
        let newest = self.hist & Self::MASK[1];
        newest != 0 && self.prefix1 & nibble_bit(newest) != 0 && self.age(0) < self.max_age_pair.as_actual()
    }

    /// Block first (or a three-key prefix that starts with block), waiting for
    /// the next key. Used to strip vanilla ATTACK while the combo is pending.
    pub fn awaiting_block_combo(&self) -> bool {
        if self.len == 0 {
            return false;
        }
        let newest = self.hist & Self::MASK[1];
        if newest == ArtToken::Block.index() as u16
            && self.prefix1 & nibble_bit(newest) != 0
            && self.age(0) < self.max_age_pair.as_actual()
        {
            return true;
        }
        self.prefix2_hit()
    }

    /// The last two keys are the first two keys of some three-key binding.
    fn prefix2_hit(&self) -> bool {
        if self.len < 2 {
            return false;
        }
        let first = (self.hist >> 4) & 0xF;
        let second = self.hist & 0xF;
        if first == 0 || second == 0 {
            return false;
        }
        let index = (first as usize - 1) * Self::TOKEN_SPAN + (second as usize - 1);
        self.prefix2[index / 64] & (1u64 << (index % 64)) != 0 && self.age(1) < self.max_age_stage.as_actual()
    }

    /// Whether the physical key/direction for `token` is currently held.
    pub fn token_held(&self, token: ArtToken) -> bool {
        self.held & token.bit() != 0
    }

    pub fn clear(&mut self) {
        self.hist = 0;
        self.len = 0;
    }

    /// Test wrapper with the original positional signature; the prosthetic
    /// tokens are not exercised here.
    #[cfg(test)]
    pub fn tick(
        &mut self,
        up: bool,
        right: bool,
        down: bool,
        left: bool,
        block: bool,
        attack: bool,
        interact: bool,
        grapple: bool,
        jump: bool,
        sprint: bool,
        crouch: bool,
    ) {
        self.tick_with(
            up,
            right,
            down,
            left,
            block,
            attack,
            interact,
            grapple,
            jump,
            sprint,
            crouch,
            |_| true,
        );
    }

    /// Test wrapper that models which bindings are configured. One-key bindings
    /// are excluded so the wrapper keeps the old two/three-key semantics.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub fn tick_with<F>(
        &mut self,
        up: bool,
        right: bool,
        down: bool,
        left: bool,
        block: bool,
        attack: bool,
        interact: bool,
        grapple: bool,
        jump: bool,
        sprint: bool,
        crouch: bool,
        combo_is_bound: F,
    ) where
        F: Fn(ArtCombo) -> bool,
    {
        let mut held = 0u16;
        for (token, on) in [
            (ArtToken::Up, up),
            (ArtToken::Right, right),
            (ArtToken::Down, down),
            (ArtToken::Left, left),
            (ArtToken::Block, block),
            (ArtToken::Attack, attack),
            (ArtToken::Interact, interact),
            (ArtToken::Grapple, grapple),
            (ArtToken::Jump, jump),
            (ArtToken::Sprint, sprint),
            (ArtToken::Crouch, crouch),
        ] {
            if on {
                held |= token.bit();
            }
        }
        self.recompute_test_masks(&combo_is_bound);
        self.begin_frame(held);
        let pressed = held & !self.test_last_held;
        self.test_last_held = held;
        for token in ArtToken::ALL {
            if pressed & token.bit() == 0 {
                continue;
            }
            let is_bound = |key: u16| key > Self::MASK[1] && combo_is_bound(ArtCombo::from_packed(key));
            if self.push_and_match(token, is_bound).is_some() {
                break;
            }
        }
    }

    /// Derive the pending masks from a test predicate (brute force, test only).
    #[cfg(test)]
    fn recompute_test_masks<F>(&mut self, is_bound: &F)
    where
        F: Fn(ArtCombo) -> bool,
    {
        let mut prefix1 = 0u16;
        let mut prefix2 = [0u64; 3];
        for first in ArtToken::ALL {
            for second in ArtToken::ALL {
                if is_bound(ArtCombo::from_packed(pack_tokens(&[first, second]))) {
                    prefix1 |= first.bit();
                }
                for third in ArtToken::ALL {
                    if is_bound(ArtCombo::from_packed(pack_tokens(&[first, second, third]))) {
                        prefix1 |= first.bit();
                        let index = (first.index() as usize - 1) * Self::TOKEN_SPAN + (second.index() as usize - 1);
                        prefix2[index / 64] |= 1u64 << (index % 64);
                    }
                }
            }
        }
        self.prefix1 = prefix1;
        self.prefix2 = prefix2;
    }
}

#[cfg(test)]
mod test {
    use super::{ArtCombo, ArtToken, ComboWindow, DirectionBuffer, pack_tokens};
    use crate::frame::Frames;

    #[test]
    fn joystick_uses_deadzone_and_direction_hysteresis() {
        let mut buffer = DirectionBuffer::new();
        assert_eq!(
            buffer.update(Some((0.5, 0.0)), false, false, false, false),
            (false, false, false, false)
        );
        assert_eq!(
            buffer.update(Some((0.9, 0.0)), false, false, false, false),
            (false, true, false, false)
        );
        // Opposite direction uses the easier bounce threshold.
        assert_eq!(
            buffer.update(Some((-0.5, 0.0)), false, false, false, false),
            (false, false, false, true)
        );
        // Rotation needs the stricter threshold.
        assert_eq!(
            buffer.update(Some((0.0, 0.85)), false, false, false, false),
            (false, false, false, false)
        );
        assert_eq!(
            buffer.update(Some((0.0, 0.95)), false, false, false, false),
            (true, false, false, false)
        );
    }

    #[test]
    fn keyboard_directions_are_used_when_stick_is_absent() {
        let mut buffer = DirectionBuffer::new();
        assert_eq!(
            buffer.update(None, false, true, false, false),
            (false, true, false, false)
        );
    }

    #[test]
    fn test_art_button_pairs() {
        // same-frame rl
        let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, true, true, false, false, false, false, false,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Block, ArtToken::Attack))
        );

        // same-frame r+e
        let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, true, false, true, false, false, false, false,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Block, ArtToken::Interact))
        );

        // same-frame e+l
        let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, false, true, true, false, false, false, false,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Interact, ArtToken::Attack))
        );

        // sequential e+r
        let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, false, false, true, false, false, false, false,
        );
        assert!(w.take_completed_combo().is_none());
        w.tick(
            false, false, false, false, true, false, true, false, false, false, false,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Interact, ArtToken::Block))
        );

        // sequential rl with block held until attack
        let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, true, false, false, false, false, false, false,
        );
        for _ in 0..4 {
            w.tick(
                false, false, false, false, true, false, false, false, false, false, false,
            );
        }
        w.tick(
            false, false, false, false, true, true, false, false, false, false, false,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Block, ArtToken::Attack))
        );

        // block released before attack: no rl
        let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, true, false, false, false, false, false, false,
        );
        for _ in 0..6 {
            w.tick(
                false, false, false, false, false, false, false, false, false, false, false,
            );
        }
        w.tick(
            false, false, false, false, false, true, false, false, false, false, false,
        );
        assert!(w.take_completed_combo().is_none());

        // hold block past rl window then attack: no rl
        let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, true, false, false, false, false, false, false,
        );
        for _ in 0..6 {
            w.tick(
                false, false, false, false, true, false, false, false, false, false, false,
            );
        }
        w.tick(
            false, false, false, false, true, true, false, false, false, false, false,
        );
        assert!(w.take_completed_combo().is_none());
        assert!(w.take_late_rl_rejected());

        // within rl window while both held
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, true, false, false, false, false, false, false,
        );
        for _ in 0..10 {
            w.tick(
                false, false, false, false, true, false, false, false, false, false, false,
            );
        }
        w.tick(
            false, false, false, false, true, true, false, false, false, false, false,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Block, ArtToken::Attack))
        );

        // The grapple key is an independent token and can form the same pairs as interact.
        let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, false, false, false, true, false, false, false,
        );
        assert!(w.take_completed_combo().is_none());
        w.tick(
            false, false, false, false, false, true, false, true, false, false, false,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Grapple, ArtToken::Attack))
        );

        // f then r
        let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, false, false, false, true, false, false, false,
        );
        w.tick(
            false, false, false, false, true, false, false, true, false, false, false,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Grapple, ArtToken::Block))
        );
        assert!(w.token_held(ArtToken::Grapple));
    }

    #[test]
    fn triple_combo_fires_after_unbound_pair_prefix() {
        let triple = ArtCombo::triple(ArtToken::Up, ArtToken::Right, ArtToken::Attack);
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));

        w.tick_with(
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        assert!(w.take_completed_combo().is_none());

        // Middle key arrives while the first key is still held.
        w.tick_with(
            true,
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        assert!(w.take_completed_combo().is_none());

        // Tail arrives while both upstream keys are still held.
        w.tick_with(
            true,
            true,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        assert_eq!(w.take_completed_combo(), Some(triple));
    }

    #[test]
    fn failed_triple_retains_tail_key_as_new_sequence_start() {
        let pair = ArtCombo::pair(ArtToken::Block, ArtToken::Up);
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));

        // Down -> Jump is an unbound pair prefix, so Jump becomes the middle
        // key of a possible three-key combo.
        w.tick_with(
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == pair,
        );
        w.tick_with(
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            |combo| combo == pair,
        );

        // Down+Jump+Block is not bound. The failed triple's tail key (Block)
        // must remain as the first key for the next sequence.
        w.tick_with(
            false,
            false,
            true,
            false,
            true,
            false,
            false,
            false,
            true,
            false,
            false,
            |combo| combo == pair,
        );
        assert!(w.take_completed_combo().is_none());
        assert!(w.awaiting_second());

        // Forward while Block is still held now completes Block+Forward.
        w.tick_with(
            true,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == pair,
        );
        assert_eq!(w.take_completed_combo(), Some(pair));
    }

    #[test]
    fn triple_requires_every_upstream_key_to_stay_held() {
        let triple = ArtCombo::triple(ArtToken::Up, ArtToken::Right, ArtToken::Attack);

        // Releasing the first key before the middle edge invalidates it.
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.tick_with(
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        w.tick_with(
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        assert!(w.take_completed_combo().is_none());

        // Releasing the middle key before the tail edge also invalidates it.
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.tick_with(
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        w.tick_with(
            true,
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        w.tick_with(
            true,
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        assert!(w.take_completed_combo().is_none());
    }

    #[test]
    fn unbound_block_attack_prefix_uses_three_key_window() {
        let triple = ArtCombo::triple(ArtToken::Block, ArtToken::Attack, ArtToken::Interact);
        // The normal rl double window is only 0.1s, but the triple stage is 0.3s.
        let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
        w.tick_with(
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        for _ in 0..10 {
            w.tick_with(
                false,
                false,
                false,
                false,
                true,
                false,
                false,
                false,
                false,
                false,
                false,
                |combo| combo == triple,
            );
        }
        w.tick_with(
            false,
            false,
            false,
            false,
            true,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );

        w.tick_with(
            false,
            false,
            false,
            false,
            true,
            true,
            true,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        assert_eq!(w.take_completed_combo(), Some(triple));
    }

    #[test]
    fn triple_first_to_middle_expires_after_three_tenths_of_a_second() {
        let triple = ArtCombo::triple(ArtToken::Attack, ArtToken::Right, ArtToken::Jump);
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));

        // Attack normally has a longer double-key window, but the triple
        // first -> middle stage is capped at 0.3s.
        w.tick_with(
            false,
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        for _ in 0..18 {
            w.tick_with(
                false,
                false,
                false,
                false,
                false,
                true,
                false,
                false,
                false,
                false,
                false,
                |combo| combo == triple,
            );
        }
        w.tick_with(
            false,
            true,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        assert!(w.take_completed_combo().is_none());
    }

    #[test]
    fn triple_middle_to_tail_allows_one_second() {
        let triple = ArtCombo::triple(ArtToken::Attack, ArtToken::Right, ArtToken::Jump);
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));

        w.tick_with(
            false,
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        w.tick_with(
            false,
            true,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );

        // A 0.5s pause between the middle and tail key still fires.
        for _ in 0..30 {
            w.tick_with(
                false,
                true,
                false,
                false,
                false,
                true,
                false,
                false,
                false,
                false,
                false,
                |combo| combo == triple,
            );
        }
        w.tick_with(
            false,
            true,
            false,
            false,
            false,
            true,
            false,
            false,
            true,
            false,
            false,
            |combo| combo == triple,
        );
        assert_eq!(w.take_completed_combo(), Some(triple));

        // Exactly one second (60 frames) after the middle key expires.
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.tick_with(
            false,
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        w.tick_with(
            false,
            true,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == triple,
        );
        for _ in 0..60 {
            w.tick_with(
                false,
                true,
                false,
                false,
                false,
                true,
                false,
                false,
                false,
                false,
                false,
                |combo| combo == triple,
            );
        }
        w.tick_with(
            false,
            true,
            false,
            false,
            false,
            true,
            false,
            false,
            true,
            false,
            false,
            |combo| combo == triple,
        );
        assert!(w.take_completed_combo().is_none());
    }

    #[test]
    fn pair_requires_first_key_held_when_tail_is_pressed() {
        let pair = ArtCombo::pair(ArtToken::Up, ArtToken::Attack);
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));

        w.tick_with(
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == pair,
        );
        // Releasing the first key before the tail edge invalidates the pair.
        w.tick_with(
            false,
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == pair,
        );
        assert!(w.take_completed_combo().is_none());

        // With the first key still held, the same pair fires.
        w.tick_with(
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == pair,
        );
        w.tick_with(
            true,
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == pair,
        );
        assert_eq!(w.take_completed_combo(), Some(pair));
    }

    #[test]
    fn bound_pair_takes_priority_and_skips_third_key_same_frame() {
        let pair = ArtCombo::pair(ArtToken::Interact, ArtToken::Jump);
        let triple = ArtCombo::triple(ArtToken::Interact, ArtToken::Jump, ArtToken::Attack);
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));

        // interact, jump and attack all get pressed on the same frame. The
        // interact+jump pair is configured, so the attack edge must not be
        // judged as the third token at all.
        w.tick_with(
            false,
            false,
            false,
            false,
            false,
            true,
            true,
            false,
            true,
            false,
            false,
            |combo| combo == pair || combo == triple,
        );
        assert_eq!(w.take_completed_combo(), Some(pair));
    }

    #[test]
    fn triple_is_not_judged_after_pair_already_fired() {
        let pair = ArtCombo::pair(ArtToken::Interact, ArtToken::Interact);
        let triple = ArtCombo::triple(ArtToken::Interact, ArtToken::Interact, ArtToken::Attack);
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));

        w.tick_with(
            false,
            false,
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            |combo| combo == pair || combo == triple,
        );
        w.tick_with(
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            |combo| combo == pair || combo == triple,
        );
        w.tick_with(
            false,
            false,
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            false,
            false,
            |combo| combo == pair || combo == triple,
        );
        assert_eq!(w.take_completed_combo(), Some(pair));
        w.clear();

        // After the pair fired, a later attack edge starts a new sequence and
        // cannot retroactively turn the already-consumed pair into a triple.
        w.tick_with(
            false,
            false,
            false,
            false,
            false,
            true,
            true,
            false,
            false,
            false,
            false,
            |combo| combo == pair || combo == triple,
        );
        assert!(w.take_completed_combo().is_none());
    }

    #[test]
    fn test_jump_sprint_crouch_tokens() {
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, false, false, false, false, true, false, false,
        );
        assert!(w.token_held(ArtToken::Jump));
        assert!(w.take_completed_combo().is_none());
        w.tick(
            false, false, false, false, false, true, false, false, true, false, false,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Jump, ArtToken::Attack))
        );

        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, false, false, false, false, false, true, false,
        );
        assert!(w.token_held(ArtToken::Sprint));
        w.tick(
            false, false, false, false, false, true, false, false, false, true, false,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Sprint, ArtToken::Attack))
        );

        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.tick(
            false, false, false, false, false, false, false, false, false, false, true,
        );
        assert!(w.token_held(ArtToken::Crouch));
        w.tick(
            false, false, false, false, false, true, false, false, false, false, true,
        );
        assert_eq!(
            w.take_completed_combo(),
            Some(ArtCombo::pair(ArtToken::Crouch, ArtToken::Attack))
        );
    }

    // ---- unified table: prosthetic tokens and shared windows ----

    fn press(w: &mut ComboWindow, token: ArtToken, table: &[u16]) -> Option<u16> {
        let is_bound = |key: u16| table.contains(&key);
        w.push_and_match(token, is_bound)
    }

    #[test]
    fn bare_q_and_t_bindings_fire_immediately() {
        let table = [
            pack_tokens(&[ArtToken::ProstheticUse]),
            pack_tokens(&[ArtToken::ProstheticSwitch]),
        ];

        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.begin_frame(ArtToken::ProstheticUse.bit());
        assert_eq!(
            press(&mut w, ArtToken::ProstheticUse, &table),
            Some(pack_tokens(&[ArtToken::ProstheticUse]))
        );

        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.begin_frame(ArtToken::ProstheticSwitch.bit());
        assert_eq!(
            press(&mut w, ArtToken::ProstheticSwitch, &table),
            Some(pack_tokens(&[ArtToken::ProstheticSwitch]))
        );
    }

    #[test]
    fn direction_then_t_prefers_the_bound_pair_over_the_bare_key() {
        let table = [
            pack_tokens(&[ArtToken::Up, ArtToken::ProstheticUse]),
            pack_tokens(&[ArtToken::ProstheticUse]),
        ];
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));

        let up_held = ArtToken::Up.bit();
        w.begin_frame(up_held);
        assert_eq!(press(&mut w, ArtToken::Up, &table), None);

        let both = up_held | ArtToken::ProstheticUse.bit();
        w.begin_frame(both);
        assert_eq!(
            press(&mut w, ArtToken::ProstheticUse, &table),
            Some(pack_tokens(&[ArtToken::Up, ArtToken::ProstheticUse]))
        );
    }

    #[test]
    fn every_two_key_binding_uses_the_configured_pair_window() {
        // Art (`l` first) and tool (`↑` first) pairs both use the same window;
        // 10 idle frames exceed the configured 6, whatever the first key is.
        let table = [
            pack_tokens(&[ArtToken::Attack, ArtToken::ProstheticUse]),
            pack_tokens(&[ArtToken::Up, ArtToken::Attack]),
        ];
        for first in [ArtToken::Attack, ArtToken::Up] {
            let mut w = ComboWindow::new(Frames::standard(6), Frames::standard(18), Frames::standard(60));
            w.begin_frame(first.bit());
            assert_eq!(press(&mut w, first, &table), None);
            for _ in 0..10 {
                w.begin_frame(first.bit());
            }
            let both = first.bit() | ArtToken::Attack.bit();
            w.begin_frame(both);
            assert_eq!(press(&mut w, ArtToken::Attack, &table), None, "first={first:?}");
        }

        // Within the window the same pair fires.
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.begin_frame(ArtToken::Up.bit());
        press(&mut w, ArtToken::Up, &table);
        let both = ArtToken::Up.bit() | ArtToken::Attack.bit();
        w.begin_frame(both);
        assert_eq!(
            press(&mut w, ArtToken::Attack, &table),
            Some(pack_tokens(&[ArtToken::Up, ArtToken::Attack]))
        );
    }

    #[test]
    fn three_key_windows_follow_the_configured_stage_and_tail_values() {
        let table = [pack_tokens(&[ArtToken::Up, ArtToken::Right, ArtToken::ProstheticUse])];
        // First -> middle allows 30 frames; middle -> tail allows 3.
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(30), Frames::standard(3));

        let up_right = ArtToken::Up.bit() | ArtToken::Right.bit();
        w.begin_frame(ArtToken::Up.bit());
        press(&mut w, ArtToken::Up, &table);
        for _ in 0..20 {
            w.begin_frame(ArtToken::Up.bit());
        }
        w.begin_frame(up_right);
        assert_eq!(press(&mut w, ArtToken::Right, &table), None);

        let all = up_right | ArtToken::ProstheticUse.bit();
        w.begin_frame(all);
        assert_eq!(
            press(&mut w, ArtToken::ProstheticUse, &table),
            Some(pack_tokens(&[ArtToken::Up, ArtToken::Right, ArtToken::ProstheticUse]))
        );

        // The same 4-frame middle -> tail gap fails with a 3 frame tail window.
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(30), Frames::standard(3));
        w.begin_frame(ArtToken::Up.bit());
        press(&mut w, ArtToken::Up, &table);
        w.begin_frame(up_right);
        press(&mut w, ArtToken::Right, &table);
        for _ in 0..4 {
            w.begin_frame(up_right);
        }
        w.begin_frame(all);
        assert_eq!(press(&mut w, ArtToken::ProstheticUse, &table), None);
    }

    #[test]
    fn tool_triple_requires_the_hold_chain() {
        let table = [pack_tokens(&[ArtToken::Up, ArtToken::Right, ArtToken::ProstheticUse])];
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));

        w.begin_frame(ArtToken::Up.bit());
        press(&mut w, ArtToken::Up, &table);
        let up_right = ArtToken::Up.bit() | ArtToken::Right.bit();
        w.begin_frame(up_right);
        press(&mut w, ArtToken::Right, &table);

        // Up released before the tail: the triple must not fire.
        let right_use = ArtToken::Right.bit() | ArtToken::ProstheticUse.bit();
        w.begin_frame(right_use);
        assert_eq!(press(&mut w, ArtToken::ProstheticUse, &table), None);

        // With the whole chain held it fires.
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));
        w.begin_frame(ArtToken::Up.bit());
        press(&mut w, ArtToken::Up, &table);
        w.begin_frame(up_right);
        press(&mut w, ArtToken::Right, &table);
        let all = up_right | ArtToken::ProstheticUse.bit();
        w.begin_frame(all);
        assert_eq!(
            press(&mut w, ArtToken::ProstheticUse, &table),
            Some(pack_tokens(&[ArtToken::Up, ArtToken::Right, ArtToken::ProstheticUse]))
        );
    }

    #[test]
    fn cross_category_longest_suffix_wins() {
        let table = [
            pack_tokens(&[ArtToken::Block, ArtToken::Up, ArtToken::Attack]),
            pack_tokens(&[ArtToken::Up, ArtToken::Attack]),
        ];
        let mut w = ComboWindow::new(Frames::standard(18), Frames::standard(18), Frames::standard(60));

        let block = ArtToken::Block.bit();
        w.begin_frame(block);
        assert_eq!(press(&mut w, ArtToken::Block, &table), None);

        let block_up = block | ArtToken::Up.bit();
        w.begin_frame(block_up);
        assert_eq!(press(&mut w, ArtToken::Up, &table), None);

        let all = block_up | ArtToken::Attack.bit();
        w.begin_frame(all);
        assert_eq!(
            press(&mut w, ArtToken::Attack, &table),
            Some(pack_tokens(&[ArtToken::Block, ArtToken::Up, ArtToken::Attack]))
        );
    }
}
