//! Logical paper coordinates (1920x1080 stage). The same cells drive
//! DefineEditText placement, hit testing and the runtime data binding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Read,
    Edit,
    Settings,
    Scheme,
    Timing,
    Current,
    Mode,
    Hint,
    Status,
    Profile,
    Heading,
    TimingLabel(usize),
    Adjust(usize, i32),
    Message(usize),
    Prev,
    Next,
    Add,
    Delete,
    ModePrev,
    ModeNext,
    Slot(usize),
    Key(usize),
    Lock,
    Window(usize),
    ProfilePrev,
    ProfileNext,
    Apply,
    Name,
    Create,
    Rename,
    Remove,
    Save,
    Reset,
    Cancel,
    Confirm(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub size: u16,
    pub action: Action,
}
pub fn legacy_cells() -> &'static [Cell] {
    use Action::*;
    static CELLS: std::sync::OnceLock<Vec<Cell>> = std::sync::OnceLock::new();
    CELLS.get_or_init(|| {
        let mut out = Vec::new();
        let mut row = |n: i32, size: u16, entries: &[(i32, Action)]| {
            let mut x = 42;
            for &(w, action) in entries {
                out.push(Cell {
                    x,
                    y: 84 + n * 34,
                    w,
                    size,
                    action,
                });
                x += w;
            }
            debug_assert_eq!(x, 682);
        };
        row(0, 21, &[(56, Prev), (272, Read), (56, Next), (128, Add), (128, Delete)]);
        row(1, 20, &[(56, ModePrev), (176, Read), (56, ModeNext), (352, Read)]);
        row(2, 21, &[(212, Slot(0)), (216, Slot(1)), (212, Slot(2))]);
        row(3, 18, &[(640, Read)]);
        for n in 0..3 {
            let k = n * 4;
            row(
                4 + n as i32,
                20,
                &[(160, Key(k)), (160, Key(k + 1)), (160, Key(k + 2)), (160, Key(k + 3))],
            );
        }
        row(7, 18, &[(640, Read)]);
        row(8, 18, &[(212, Window(0)), (216, Window(1)), (212, Window(2))]);
        row(
            9,
            18,
            &[(56, ProfilePrev), (376, Read), (56, ProfileNext), (152, Apply)],
        );
        row(10, 18, &[(280, Name), (110, Create), (140, Rename), (110, Remove)]);
        row(11, 18, &[(640, Read)]);
        row(12, 22, &[(212, Save), (216, Reset), (212, Cancel)]);
        row(13, 17, &[(640, Read)]);
        for n in 0..8 {
            row(2 + n, 19, &[(640, Read)]);
        }
        row(11, 20, &[(212, Confirm(0)), (216, Confirm(1)), (212, Confirm(2))]);
        out
    })
}

// V2's geometry is frozen: the installer reproduces it byte for byte before
// removing a previous installation. V3 splits captions from their values.
pub const MODAL: usize = 49;
pub const PAIR: usize = 47;
pub fn v3_cells() -> &'static [Cell] {
    static LAYOUT: std::sync::OnceLock<Vec<Cell>> = std::sync::OnceLock::new();
    LAYOUT.get_or_init(|| {
        let mut c = legacy_cells().to_vec();
        let modal = c.split_off(42);
        for cell in &mut c {
            let row = (cell.y - 84) / 34;
            cell.y = 78 + row * 37 + if row >= 7 { 8 } else { 0 } + if row >= 9 { 8 } else { 0 };
        }
        let mut extra = |row: usize, x, w, action| {
            c.push(Cell {
                x,
                y: c[row].y,
                w,
                action,
                size: 19,
            });
        };
        extra(0, 42, 152, Action::Read);
        for i in 0..3 {
            extra(26, 42 + i * 214, 100, Action::Read);
        }
        extra(29, 42, 120, Action::Read);
        extra(9, 160, 182, Action::Slot(0));
        extra(9, 382, 182, Action::Slot(1));
        c.extend(modal);
        for (i, x, w) in [
            (0, 194, 54),
            (1, 248, 124),
            (2, 372, 54),
            (3, 426, 128),
            (4, 554, 128),
            (8, 42, 152),
            (5, 194, 54),
            (6, 248, 124),
            (7, 372, 54),
            (26, 142, 112),
            (27, 356, 112),
            (28, 570, 112),
            (29, 162, 54),
            (30, 216, 260),
            (31, 476, 54),
        ] {
            c[i].x = x;
            c[i].w = w;
        }
        c[6].size = 18;
        // The last grid cell is unused; centre the three remaining actions.
        for i in 0..3 {
            c[21 + i].x += 80;
        }
        c[24].action = Action::Read;
        c
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    Ink,
    Cap,
    None,
}
pub fn backdrop(index: usize) -> Backdrop {
    match index {
        1 | 6 | 9..=11 | 26..=28 | 30 | 33 | 47 | 48 => Backdrop::Cap,
        0 | 2 | 5 | 7 | 24 | 29 | 31 | 49..=56 => Backdrop::None,
        _ => Backdrop::Ink,
    }
}
pub fn layer(index: usize) -> usize {
    match index {
        9..=11 => 2,
        PAIR..MODAL => 1,
        MODAL..=59 => 3,
        60..=61 => 4,
        62 => 5,
        _ => 0,
    }
}

// Keep V3 reproducible for verifying existing installations before migration.
// In V4 the six background sprites occupy depths 44..49, below text at 50.
pub const HEIGHT: i32 = 38;
pub const LAYERS: usize = 6;
pub fn cells() -> &'static [Cell] {
    static V4: std::sync::OnceLock<Vec<Cell>> = std::sync::OnceLock::new();
    V4.get_or_init(|| {
        let mut c = v3_cells().to_vec();
        for (i, cell) in c.iter_mut().enumerate() {
            cell.size = 24;
            if i < MODAL {
                let row = (cell.y - 78) / 37;
                cell.y = 76 + row * 41 + if row >= 7 { 6 } else { 0 } + if row >= 9 { 6 } else { 0 };
            } else if i < MODAL + 8 {
                cell.y = 150 + (i - MODAL) as i32 * 41;
            } else {
                cell.y = 500;
            }
        }
        // Keep BI41 reserved so subsequent field names remain stable.
        c[41].y = 0;
        c[6].w = 152;
        c[7].x = 400;
        for (i, x, w) in [
            (26, 130, 124),
            (27, 344, 124),
            (28, 558, 124),
            (43, 42, 88),
            (44, 256, 88),
            (45, 470, 88),
        ] {
            c[i].x = x;
            c[i].w = w;
        }
        for (i, x) in [(0, 108), (1, 376), (0, 242)] {
            c.push(Cell {
                x,
                y: 500,
                w: 240,
                size: 24,
                action: Action::Confirm(i),
            });
        }
        c
    })
}

// The old layouts above are only used to verify and strip installed patches.
// V5 uses one descriptor per field for rendering and input, with no positional
// dependencies between the encoder and the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    View,
    Edit,
    Settings,
    Pair,
    Triple,
    Message,
    One,
    Two,
    Three,
    Empty,
    Profiles,
    Single,
    ToolKeys,
    NormalKeys,
}
pub const PANELS: usize = 14;
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub cell: Cell,
    pub panel: Panel,
    pub style: Backdrop,
}
impl Field {
    pub fn interactive(&self) -> bool {
        use Action::*;
        !matches!(
            self.cell.action,
            Read | Scheme | Timing | Mode | Hint | Status | Profile | Heading | TimingLabel(_) | Message(_)
        )
    }
    pub fn height(&self) -> i32 {
        if self.cell.size >= 28 { 48 } else { 38 }
    }
    pub fn accent(&self) -> bool {
        self.interactive() && self.style != Backdrop::None
    }
}
pub fn fields() -> &'static [Field] {
    static TABLE: std::sync::OnceLock<Vec<Field>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| guide_fields(7))
}
// Recreate v5 exactly for validating and upgrading existing installations.
pub fn guide_fields(version: u8) -> Vec<Field> {
    let legacy = version == 5;
    use Action::*;
    use Backdrop::{Cap, Ink, None as Plain};
    use Panel::{Pair, Triple, View};
    let mut result = vec![];
    let mut add = |panel, action, x, y, w, size, style| {
        result.push(Field {
            cell: Cell { x, y, w, size, action },
            panel,
            style,
        })
    };
    add(View, Prev, 143, 91, 65, 24, Plain);
    add(View, Scheme, 208, 91, 308, 24, Plain);
    add(View, Next, 516, 91, 65, 24, Plain);
    for (panel, count, x) in [(Pair, 2, 132), (Triple, 3, 12)] {
        for i in 0..count {
            add(panel, Slot(i), x + i as i32 * 240, 163, 220, 28, Cap);
        }
    }
    add(View, Timing, 42, 232, 640, 21, Plain);
    for (i, action) in [Edit, Add, Delete].into_iter().enumerate() {
        add(View, action, 142, 303 + i as i32 * 62, 440, 24, Ink);
    }
    if legacy {
        add(View, Current, 42, 538, 389, 21, Plain);
    } else {
        add(View, Current, 42, 534, 389, 24, Ink);
    }
    add(View, Settings, 449, 534, 222, 24, Ink);
    let edit = Panel::Edit;
    add(edit, ModePrev, 167, 91, 65, 24, Plain);
    add(edit, Mode, 232, 91, 260, 24, Plain);
    add(edit, ModeNext, 492, 91, 65, 24, Plain);
    add(edit, Hint, 42, 230, 640, 21, Plain);
    if version >= 7 {
        add(Panel::Single, Slot(0), 252, 163, 220, 28, Cap);
        add(Panel::ToolKeys, Key(11), 42, 421, 180, 24, Ink);
        add(Panel::ToolKeys, Key(12), 222, 421, 180, 24, Ink);
        add(Panel::ToolKeys, Lock, 402, 421, 280, 22, Cap);
    }
    for i in 0..11 {
        let x = 42 + (i % 4) * 160 + if i >= 8 { 80 } else { 0 };
        add(
            if version >= 7 { Panel::NormalKeys } else { edit },
            Key(i as usize),
            x,
            if version >= 7 {
                275 + (i / 4) * 48
            } else {
                300 + (i / 4) * 55
            },
            160,
            24,
            Ink,
        );
    }
    add(edit, Status, 42, 470, 640, 20, Plain);
    let settings = Panel::Settings;
    add(settings, Heading, 42, if legacy { 76 } else { 112 }, 640, 24, Plain);
    for i in 0..3 {
        let y = if legacy {
            126 + i as i32 * 47
        } else {
            192 + i as i32 * 80
        };
        add(settings, TimingLabel(i), 68, y, 292, 24, Ink);
        add(settings, Adjust(i, -1), 371, y, 59, 24, Plain);
        add(settings, Window(i), 430, y, 162, 24, Cap);
        add(settings, Adjust(i, 1), 592, y, 59, 24, Plain);
    }
    if legacy {
        add(settings, ProfilePrev, 77, 298, 64, 24, Plain);
        add(settings, Profile, 141, 298, 442, 24, Cap);
        add(settings, ProfileNext, 583, 298, 64, 24, Plain);
        add(settings, Name, 110, 350, 504, 23, Cap);
        for (i, a) in [Apply, Create, Rename, Remove].into_iter().enumerate() {
            add(settings, a, 42 + i as i32 * 160, 407, 160, 23, Ink);
        }
    } else {
        let p = Panel::Profiles;
        add(p, Heading, 42, 96, 640, 24, Plain);
        add(p, ProfilePrev, 77, 164, 64, 24, Plain);
        add(p, Profile, 141, 164, 442, 24, Cap);
        add(p, ProfileNext, 583, 164, 64, 24, Plain);
        add(p, Apply, 102, 226, 250, 24, Ink);
        add(p, Remove, 372, 226, 250, 24, Ink);
        add(p, Name, 102, 320, 520, 24, Cap);
        add(p, Create, 102, 382, 250, 24, Ink);
        add(p, Rename, 372, 382, 250, 24, Ink);
        add(p, Hint, 42, 456, 640, 21, Plain);
        add(p, Cancel, 232, 535, 260, 24, Ink);
    }
    add(settings, Status, 42, 470, 640, 20, Plain);
    for panel in [edit, settings] {
        add(panel, Save, 108, 535, 240, 24, Ink);
        add(panel, Cancel, 376, 535, 240, 24, Ink);
    }
    for i in 0..8 {
        add(Panel::Message, Message(i), 42, 150 + i as i32 * 41, 640, 24, Plain);
    }
    for (panel, count, w) in [(Panel::One, 1, 260), (Panel::Two, 2, 254), (Panel::Three, 3, 212)] {
        for i in 0..count {
            add(panel, Confirm(i as usize), 362 - count * w / 2 + i * w, 500, w, 24, Ink);
        }
    }
    add(Panel::Empty, Hint, 42, 255, 640, 24, Plain);
    result
}
