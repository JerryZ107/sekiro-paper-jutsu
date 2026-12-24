//! Minimal uncompressed Scaleform/SWF reader for the skill page experiment.
//! Only edit the specific one-frame PlaceObject2 layout we understand.
use anyhow::{Context, Result, bail, ensure};
use std::collections::HashMap;

const SPRITE: u16 = 39;
const PLACE: u16 = 26;
const MARK: &[u8] = b"BI_SkillPage_v";

fn word(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}
#[derive(Copy, Clone)]
struct Tag<'a> {
    kind: u16,
    body: &'a [u8],
    raw: &'a [u8],
}
fn tags(mut data: &[u8]) -> Result<Vec<Tag<'_>>> {
    let mut result = Vec::new();
    loop {
        let raw = data;
        ensure!(data.len() >= 2, "missing tag/end");
        let header = word(data);
        data = &data[2..];
        let mut n = (header & 63) as usize;
        if n == 63 {
            ensure!(data.len() >= 4, "truncated tag length");
            n = u32::from_le_bytes(data[..4].try_into()?) as usize;
            data = &data[4..];
        }
        ensure!(n <= data.len(), "truncated tag");
        let (body, rest) = data.split_at(n);
        let kind = header >> 6;
        result.push(Tag {
            kind,
            body,
            raw: &raw[..raw.len() - rest.len()],
        });
        if kind == 0 {
            ensure!(n == 0 && rest.iter().all(|&x| x == 0), "unexpected data after end");
            return Ok(result);
        }
        data = rest;
    }
}
fn emit(out: &mut Vec<u8>, kind: u16, data: &[u8]) {
    out.extend(((kind << 6) | 63).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
}
fn children(t: Tag<'_>) -> Result<Vec<Tag<'_>>> {
    ensure!(
        t.body.len() >= 4 && word(&t.body[2..]) == 1,
        "expected one-frame sprite"
    );
    tags(&t.body[4..])
}
fn named<'a>(list: &[Tag<'a>], name: &str) -> Result<Tag<'a>> {
    let suffix = format!("{name}\0");
    let mut matches = list
        .iter()
        .filter(|t| matches!(t.kind, 26 | 70) && t.body.ends_with(suffix.as_bytes()))
        .filter(|t| {
            t.kind != PLACE
                || t.body.first() != Some(&0x26)
                || t.body.len() < 6
                || t.body.len() == 5 + (7 + 2 * ((t.body[5] >> 1) & 31) as usize).div_ceil(8) + suffix.len()
        });
    let t = *matches.next().with_context(|| format!("missing {name}"))?;
    ensure!(
        matches.next().is_none() && t.kind == PLACE && t.body.len() >= 6 + suffix.len() && t.body[0] == 0x26,
        "unexpected {name} placement"
    );
    let matrix = &t.body[5..t.body.len() - suffix.len()];
    ensure!(
        matrix[0] >> 6 == 0 && (7 + 2 * ((matrix[0] >> 1) & 31) as usize).div_ceil(8) == matrix.len(),
        "unsupported {name} transform"
    );
    Ok(t)
}
fn id(t: Tag<'_>) -> u16 {
    word(&t.body[3..])
}
fn pos(t: Tag<'_>) -> Result<(i32, i32)> {
    let n = (t.body[5] >> 1) & 31;
    ensure!((1..=16).contains(&n), "unexpected tab coordinates");
    let mut bits = 0u64;
    for &x in &t.body[5..5 + (7 + 2 * n as usize).div_ceil(8)] {
        bits = bits << 8 | x as u64
    }
    bits >>= (8 - (7 + 2 * n) % 8) % 8;
    let signed = |v: u64| ((v as i32) << (32 - n)) >> (32 - n);
    Ok((signed(bits >> n), signed(bits)))
}
fn place(out: &mut Vec<u8>, depth: u16, sprite: u16, x: i32, y: i32, name: &str) -> Result<()> {
    let mut p = vec![0x26];
    p.extend(depth.to_le_bytes());
    p.extend(sprite.to_le_bytes());
    // MATRIX with no scale/rotation and two signed 16-bit twip offsets.
    let bits = (16u64 << 33) | ((i16::try_from(x)? as u16 as u64) << 17) | ((i16::try_from(y)? as u16 as u64) << 1);
    p.extend(&bits.to_be_bytes()[3..]);
    p.extend(name.as_bytes());
    p.push(0);
    emit(out, PLACE, &p);
    Ok(())
}
fn offset(file: &[u8], part: &[u8]) -> usize {
    part.as_ptr() as usize - file.as_ptr() as usize
}
fn resize(mut file: Vec<u8>, padding: usize) -> Result<Vec<u8>> {
    let len = u32::try_from(file.len() - padding)?;
    file[4..8].copy_from_slice(&len.to_le_bytes());
    Ok(file)
}

// Return the desired bytes. On removal, reconstruct and compare the complete
// patch before stripping it so later edits to our sprites cannot be lost.
pub(super) fn transform(file: &[u8], enable: bool) -> Result<Vec<u8>> {
    patch(file, enable, 7)
}
pub(super) fn transform_picker(file: &[u8], enable: bool) -> Result<Vec<u8>> {
    patch(file, enable, 9)
}

fn patch(file: &[u8], enable: bool, version: u8) -> Result<Vec<u8>> {
    ensure!(
        file.len() > 12 && file.starts_with(b"GFX\x0b"),
        "invalid/unrecognized GFX"
    );
    let start = 12 + (5 + 4 * (file[8] >> 3) as usize).div_ceil(8);
    let end = u32::from_le_bytes(file[4..8].try_into()?) as usize;
    ensure!(
        end <= file.len() && file.len() - end < 16 && file[end..].iter().all(|&b| b == 0),
        "invalid GFX padding"
    );
    let padding = file.len() - end;
    let list = tags(file.get(start..end).context("invalid RECT")?)?;
    let mut sprites = HashMap::new();
    let mut used = vec![false; 65536];
    let mut max = 0;
    for &t in &list {
        match t.kind {
            2 | 6 | 7 | 10 | 11 | 14 | 20 | 21 | 22 | 32 | 33 | 34 | 35 | 36 | 37 | 39 | 46 | 48 | 75 | 83 | 84
            | 87 | 90 | 91 | 1001 | 1009 => {
                ensure!(t.body.len() >= 2, "short definition");
                let key = word(t.body);
                used[key as usize] = true;
                max = max.max(key);
                if t.kind == SPRITE {
                    ensure!(sprites.insert(key, t).is_none(), "duplicate sprite");
                }
            }
            71 => ensure!(t.body.ends_with(&[0, 1, 0, 0, 0]), "unexpected font imports"),
            0 | 1 | 9 | 26 | 28 | 43 | 69 | 70 | 76 | 82 | 86 | 1000 => (),
            k => bail!("unrecognized GFX tag {k}"),
        }
    }
    let get = |i: u16| sprites.get(&i).copied().with_context(|| format!("missing sprite {i}"));
    let picker = matches!(version, 8 | 9);
    let state = get(id(named(&list, if picker { "WindowList" } else { "State_4" })?))?;
    let state_items = children(state)?;
    let link = named(&state_items, if picker { "ItemText_Skill" } else { "ItemText" })?;
    let detail = get(id(link))?;
    let items = children(detail)?;
    let tab = get(id(named(&items, "PageTab")?))?;
    let buttons = children(tab)?;
    let at = offset(file, state.raw);
    let shared = || -> Result<_> {
        if picker {
            let tool = named(&state_items, "ItemText")?;
            return Ok((at, link, tool, tool));
        }
        let equip = get(id(named(&list, "State_0")?))?;
        let window = get(id(named(&children(equip)?, "WindowList")?))?;
        let inv = get(id(named(&list, "State_1")?))?;
        let art = named(&children(window)?, "ItemText_Skill")?;
        let tool = named(&children(window)?, "ItemText")?;
        let inventory = named(&children(inv)?, "ItemText")?;
        ensure!(
            id(art) == id(link) && id(tool) == id(inventory),
            "divergent equipment detail links"
        );
        let start = offset(file, window.raw);
        ensure!(start < at && start < offset(file, inv.raw), "unexpected window order");
        Ok((start, art, tool, inventory))
    };
    let ptr = offset(file, link.body) + 3;
    if file.windows(MARK.len()).any(|w| w == MARK) {
        let label = items
            .iter()
            .find(|t| t.kind == 43 && t.body.starts_with(MARK))
            .context("foreign or incomplete BI marker")?;
        let label = std::str::from_utf8(&label.body[MARK.len()..])?
            .strip_suffix('\0')
            .context("bad BI label")?;
        let (prior, old) = label.split_once('_').context("invalid BI version")?;
        let prior = prior.parse::<u8>()?;
        ensure!(
            if picker { matches!(prior, 8 | 9) } else { matches!(prior, 1..=7) },
            "unsupported BI version"
        );
        let (old, common) = old.split_once('_').unwrap_or((old, ""));
        let old = old.parse::<u16>()?;
        let from = offset(file, tab.raw);
        ensure!(from < at, "invalid BI sprite order");
        let mut clean = file.to_vec();
        clean[ptr..ptr + 2].copy_from_slice(&old.to_le_bytes());
        let stop = if prior >= 7 {
            let (start, art, tool, inv) = shared()?;
            let common = common.parse::<u16>()?;
            for (t, original) in [(art, old), (tool, common), (inv, common)] {
                let p = offset(file, t.body) + 3;
                clean[p..p + 2].copy_from_slice(&original.to_le_bytes());
            }
            start
        } else {
            at
        };
        ensure!(from < stop, "invalid detail range");
        clean.drain(from..stop);
        let clean = resize(clean, padding)?;
        ensure!(
            !clean.windows(MARK.len()).any(|w| w == MARK) && patch(&clean, true, prior)? == file,
            "BI sprites changed since install"
        );
        return if enable && prior != version {
            patch(&clean, true, version)
        } else {
            Ok(if enable { file.to_vec() } else { clean })
        };
    }
    if !enable {
        return Ok(file.to_vec());
    }
    ensure!(
        offset(file, tab.raw) < at && offset(file, detail.raw) < at,
        "unexpected sprite order or ID limit"
    );
    let links = if version >= 7 { Some(shared()?) } else { None };
    let at = links.map_or(at, |l| l.0);
    // Preserve historical IDs for round-trip checks. New pages can wrap
    // into holes when another mod defines high-numbered characters.
    let mut free = (max.saturating_add(1)..=u16::MAX)
        .chain(1..=max)
        .filter(|&key| !used[key as usize]);
    let mut allocate = || free.next().context("no available GFX character IDs");
    let (new_tab, blank, new_detail) = (allocate()?, allocate()?, allocate()?);
    let common_detail = if version >= 7 { allocate()? } else { 0 };
    let first = named(&buttons, "Item_0_0")?;
    let second = named(&buttons, "Item_0_1")?;
    let arrow = named(&buttons, "RightArrow")?;
    let (x, y) = pos(first)?;
    let (x2, y2) = pos(second)?;
    let (ax, ay) = pos(arrow)?;
    let step = x2 - x;
    ensure!(
        buttons.len() == 5
            && buttons[3].kind == 1
            && id(first) == id(second)
            && y == y2
            && (200..=1200).contains(&step),
        "unexpected PageTab layout"
    );
    let page = named(&items, "ItemText_1")?;
    named(&items, "ItemText_0")?;
    ensure!(
        items.len() == 5 && items[3].kind == 1 && items[..3].iter().all(|t| word(&t.body[1..]) != 2),
        "unexpected page layout"
    );
    let mut extra = vec![];
    let mut bar = new_tab.to_le_bytes().to_vec();
    bar.extend([1, 0]);
    place(&mut bar, 1, id(first), x - step, y, "Item_0_0")?;
    place(&mut bar, 4, id(first), x, y, "Item_0_1")?;
    place(&mut bar, 5, id(first), x2, y, "Item_0_2")?;
    place(&mut bar, 7, id(arrow), ax - step, ay, "RightArrow")?;
    bar.extend([64, 0, 0, 0]);
    emit(&mut extra, SPRITE, &bar);
    // Preserve the controls page paper and ruled lines.
    let mut paper = blank.to_le_bytes().to_vec();
    paper.extend([1, 0]);
    let source = children(get(id(page))?)?;
    if version >= 2 {
        // Keep the native ink header and Text_0 title. The game's own
        // detail refresh populates this title, including localized mod names.
        ensure!(
            source
                .iter()
                .any(|t| t.kind == 70 && t.body.windows(7).any(|w| w == b"Text_0\0")),
            "missing skill title"
        );
    }
    let mut layers = 0;
    for t in source {
        if version >= 2
            && ((t.kind == PLACE
                && t.body.len() >= 5
                && t.body[0] == 6
                && !picker
                && matches!(word(&t.body[1..]), 39 | 41))
                || (t.kind == 70 && t.body.windows(7).any(|w| w == b"Text_0\0")))
        {
            paper.extend(t.raw);
        }
        if t.kind == PLACE
            && t.body.first() == Some(&6)
            && t.body.len() >= 5
            && word(&t.body[1..]) < if picker { 47 } else { 37 }
        {
            layers += 1;
            paper.extend(t.raw);
        }
    }
    ensure!(layers == if picker { 23 } else { 18 }, "unrecognized paper layers");
    if version >= 5 {
        guide(
            &list,
            at,
            file,
            &mut extra,
            &mut paper,
            &mut allocate,
            version,
        )?;
    } else if version >= 2 {
        let cells = if version == 2 {
            crate::skill_layout::legacy_cells()
        } else {
            let cells = if version == 3 {
                crate::skill_layout::v3_cells()
            } else {
                crate::skill_layout::cells()
            };
            let first = new_detail
                .checked_add(1 + cells.len() as u16)
                .context("backdrop ID overflow")?;
            backgrounds(&list, at, file, &mut extra, &mut paper, first, version)?;
            cells
        };
        for (i, cell) in cells.iter().enumerate() {
            let key = new_detail.checked_add(1 + i as u16).context("text ID overflow")?;
            if version >= 4 && i == 41 {
                continue;
            }
            text_cell(&mut extra, &mut paper, key, 50 + i as u16, cell, &format!("BI{i}"))?;
        }
    }
    paper.extend([64, 0, 0, 0]);
    emit(&mut extra, SPRITE, &paper);
    let mut panel = new_detail.to_le_bytes().to_vec();
    panel.extend([1, 0]);
    emit(
        &mut panel,
        43,
        format!(
            "BI_SkillPage_v{version}_{}{}\0",
            id(link),
            links.map_or(String::new(), |l| format!("_{}", id(l.2)))
        )
        .as_bytes(),
    );
    for t in items {
        if t.kind == PLACE && id(t) == word(tab.body) {
            let mut data = t.body.to_vec();
            data[3..5].copy_from_slice(&new_tab.to_le_bytes());
            emit(&mut panel, PLACE, &data);
        } else {
            panel.extend(t.raw);
            if t.kind == PLACE && t.body == page.body {
                let (px, py) = pos(page)?;
                place(&mut panel, 2, blank, px, py, "ItemText_2")?;
            }
        }
    }
    emit(&mut extra, SPRITE, &panel);
    let mut out = file.to_vec();
    out[ptr..ptr + 2].copy_from_slice(&new_detail.to_le_bytes());
    if let Some((_, art, tool, inv)) = links {
        let common = get(id(tool))?;
        let parts = children(common)?;
        let controls = named(&parts, "ItemText_1")?;
        let tabs = named(&parts, "PageTab")?;
        named(&parts, "ItemText_0")?;
        ensure!(
            id(tabs) == word(tab.body)
                && parts.len() == 5
                && parts[3].kind == 1
                && parts[..3]
                    .iter()
                    .all(|t| t.kind == PLACE && t.body.len() >= 6 && word(&t.body[1..]) != 2)
                && offset(file, common.raw) < at,
            "unrecognized inventory paper"
        );
        let mut body = common_detail.to_le_bytes().to_vec();
        body.extend([1, 0]);
        for t in parts {
            if t.raw == tabs.raw {
                let mut data = t.body.to_vec();
                data[3..5].copy_from_slice(&new_tab.to_le_bytes());
                emit(&mut body, PLACE, &data);
            } else {
                body.extend(t.raw);
                if t.raw == controls.raw {
                    let (x, y) = if t.body[5] == 0 { (0, 0) } else { pos(t)? };
                    place(&mut body, 2, blank, x, y, "ItemText_2")?;
                }
            }
        }
        emit(&mut extra, SPRITE, &body);
        for (t, target) in [(art, new_detail), (tool, common_detail), (inv, common_detail)] {
            let p = offset(file, t.body) + 3;
            out[p..p + 2].copy_from_slice(&target.to_le_bytes());
        }
    }
    out.splice(at..at, extra);
    resize(out, padding)
}

// DefineEditText using the same font class and shadow filter as the
// original control description. Coordinates are in twips.
fn text_cell(
    extra: &mut Vec<u8>,
    paper: &mut Vec<u8>,
    key: u16,
    depth: u16,
    cell: &crate::skill_layout::Cell,
    name: &str,
) -> Result<()> {
    let mut field = key.to_le_bytes().to_vec();
    // RECT: 15 signed bits per coordinate, xmin=ymin=0.
    let height = if depth >= 160 {
        if cell.size >= 28 { 48 } else { 38 }
    } else if cell.size == 24 {
        crate::skill_layout::HEIGHT
    } else {
        34
    };
    let rect = (15u128 << 67) | ((cell.w as u128 * 20) << 37) | ((height as u128 * 20) << 7);
    field.extend(&rect.to_be_bytes()[7..]);
    field.extend(b"\x8c\xa3MenuFont_01\0");
    field.extend((cell.size * 20).to_le_bytes());
    field.extend([237, 232, 214, 255, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    emit(extra, 37, &field);
    let mut placement = Vec::new();
    place(
        &mut placement,
        depth,
        key,
        (150 + cell.x) * 20,
        (cell.y - 190) * 20,
        name,
    )?;
    let mut data = vec![0x26, 1];
    data.extend(&placement[7..]);
    data.extend([
        1, 0, 0, 0, 0, 255, 0, 0, 2, 0, 0, 0, 2, 0, 0x0f, 0xc9, 0, 0, 0, 0, 3, 0, 0, 1, 0x21,
    ]);
    emit(paper, 70, &data);
    Ok(())
}

// Bit-packed SWF MATRIX and SHAPE records, most significant bit first.
#[derive(Default)]
struct Bits(Vec<u8>, usize);
impl Bits {
    fn push(&mut self, n: usize, x: i32) {
        for bit in (0..n).rev() {
            if self.1 % 8 == 0 {
                self.0.push(0)
            }
            self.0[self.1 / 8] |= (((x >> bit) & 1) as u8) << (7 - self.1 % 8);
            self.1 += 1;
        }
    }
}

// Dark inset with a two-pixel bevel, sized for localized action names.
fn keycap(out: &mut Vec<u8>, key: u16, width: i32, height: i32) {
    let w = width * 20;
    let h = height * 20;
    let mut data = key.to_le_bytes().to_vec();
    let mut bounds = Bits::default();
    bounds.push(5, 15);
    for v in [0, w, 0, h] {
        bounds.push(15, v)
    }
    data.extend(bounds.0);
    data.extend([2, 0, 112, 106, 100, 255, 0, 34, 31, 30, 255, 0, 0x20]);
    let mut path = Bits::default();
    for (fill, d, r) in [(1, 0, 56), (2, 38, 34)] {
        path.push(6, 5); // move + fillStyle1
        path.push(5, 15);
        path.push(15, d + r);
        path.push(15, d);
        path.push(2, fill);
        let (a, b) = (w - 2 * (d + r), h - 2 * (d + r));
        for (x, y) in [(a, 0), (r, r), (0, b), (-r, r), (-a, 0), (-r, -r), (0, -b), (r, -r)] {
            path.push(2, 3); // straight general line
            path.push(4, 13);
            path.push(1, 1);
            path.push(15, x);
            path.push(15, y);
        }
    }
    path.push(6, 0);
    data.extend(path.0);
    emit(out, 32, &data);
}

fn backgrounds(
    list: &[Tag<'_>],
    at: usize,
    file: &[u8],
    extra: &mut Vec<u8>,
    paper: &mut Vec<u8>,
    first: u16,
    version: u8,
) -> Result<()> {
    use crate::skill_layout::{Backdrop, backdrop, cells, layer};
    // Same centred, half-scale bitmap sprite used in the key settings list.
    let bitmap = list
        .iter()
        .find(|t| {
            t.kind == 1009
                && t.body.get(6..11) == Some(&[86, 5, 132, 0, 16])
                && t.body.get(11..27) == Some(b"MENU_ItemBase_09")
        })
        .context("missing MENU_ItemBase_09")?;
    let ink = list
        .iter()
        .find(|t| {
            t.kind == SPRITE
                && offset(file, t.raw) < at
                && t.body.len() >= 26
                && t.body[10..14] == [6, 16, 1, 0]
                && t.body[14..16] == bitmap.body[..2]
                && t.body[16..26] == [0xc5, 0, 0, 0x80, 0, 0x3a, 0x55, 0x2f, 0x5b, 0]
        })
        .context("unrecognized ink sprite")?;
    let layout = if version == 3 {
        crate::skill_layout::v3_cells()
    } else {
        cells()
    };
    let groups = if version == 3 {
        4
    } else {
        crate::skill_layout::LAYERS as u16
    };
    let height = if version == 3 { 30 } else { 36 };
    let mut next = first.checked_add(groups).context("no available shape IDs")?;
    let mut caps = HashMap::new();
    for group in 0..groups {
        let key = first + group;
        let mut sprite = key.to_le_bytes().to_vec();
        sprite.extend([1, 0]);
        for (i, c) in layout.iter().enumerate() {
            if (version >= 4 && i == 41) || layer(i) != group as usize || backdrop(i) == Backdrop::None {
                continue;
            }
            let mut p = vec![6];
            p.extend((1 + i as u16).to_le_bytes());
            let mut matrix = Bits::default();
            let (x, y) = if backdrop(i) == Backdrop::Ink {
                p.extend(word(ink.body).to_le_bytes());
                matrix.push(1, 1);
                matrix.push(5, 18);
                matrix.push(18, ((c.w - 6) * 65536) / 683);
                matrix.push(18, (height + 4) * 65536 / 66);
                (c.x + c.w / 2, c.y + height / 2)
            } else {
                let w = c.w - 16;
                let shape = *caps.entry(w).or_insert_with(|| {
                    keycap(extra, next, w, height);
                    next
                });
                if shape == next {
                    next = next.checked_add(1).context("keycap ID overflow")?;
                }
                p.extend(shape.to_le_bytes());
                matrix.push(1, 0);
                (c.x + 8, c.y)
            };
            matrix.push(1, 0);
            matrix.push(5, 16);
            matrix.push(16, (150 + x) * 20);
            matrix.push(16, (y - 190) * 20);
            p.extend(matrix.0);
            emit(&mut sprite, PLACE, &p);
        }
        sprite.extend([64, 0, 0, 0]);
        emit(extra, SPRITE, &sprite);
        place(paper, 44 + group, key, 0, 0, &format!("BIBack{group}"))?;
    }
    Ok(())
}

// V5 uses the menu's own bitmap sprites. Require the known centred/origin
// transforms so a differently anchored replacer cannot move the hit targets.
fn guide(
    list: &[Tag<'_>],
    at: usize,
    file: &[u8],
    extra: &mut Vec<u8>,
    paper: &mut Vec<u8>,
    allocate: &mut dyn FnMut() -> Result<u16>,
    version: u8,
) -> Result<()> {
    use crate::skill_layout::{Backdrop, PANELS, Panel, guide_fields};
    let legacy = version == 5;
    let picker = matches!(version, 8 | 9);
    let mut fields = guide_fields(version);
    // Picker paper origin (1437.3,453.85), main paper (911.25,343.4).
    if picker {
        for f in &mut fields {
            f.cell.x -= 526;
            f.cell.y -= 110;
        }
    }
    let mut asset = |name: &str, tail: &[u8]| -> Result<u16> {
        let bitmap = list
            .iter()
            .find(|t| {
                t.kind == 1009
                    && t.body.get(10) == Some(&(name.len() as u8))
                    && t.body.get(11..11 + name.len()) == Some(name.as_bytes())
            })
            .with_context(|| format!("missing {name}"))?;
        let sprite = list
            .iter()
            .find(|t| {
                t.kind == SPRITE
                    && (version >= 7 || offset(file, t.raw) < at)
                    && t.body.get(10..14) == Some(&[6, 16, 1, 0])
                    && t.body.get(14..16) == Some(&bitmap.body[..2])
                    && t.body.get(16..16 + tail.len()) == Some(tail)
            })
            .with_context(|| format!("unexpected {name} transform"))?;
        if offset(file, sprite.raw) >= at {
            ensure!(
                offset(file, bitmap.raw) < at && sprite.body.len() == 20 + tail.len(),
                "unsupported brush"
            );
            let id = allocate()?;
            let mut copy = sprite.body.to_vec();
            copy[..2].copy_from_slice(&id.to_le_bytes());
            emit(extra, SPRITE, &copy);
            return Ok(id);
        }
        Ok(word(sprite.body))
    };
    let ink = asset("MENU_ItemBase_09", &[0xc5, 0, 0, 0x80, 0, 0x3a, 0x55, 0x2f, 0x5b, 0])?;
    let (red, arrow) = if picker {
        let mut brush = |name: &str, w: u16, h: u16, x: i32, y: i32, sw: i32, sh: i32| -> Result<u16> {
            let bitmap = list
                .iter()
                .find(|t| {
                    t.kind == 1009
                        && t.body.get(10) == Some(&(name.len() as u8))
                        && t.body.get(11..11 + name.len()) == Some(name.as_bytes())
                })
                .context("missing picker texture")?;
            ensure!(
                word(&bitmap.body[6..]) == w && word(&bitmap.body[8..]) == h && offset(file, bitmap.raw) < at,
                "unexpected picker texture"
            );
            let id = allocate()?;
            let mut data = id.to_le_bytes().to_vec();
            data.extend([1, 0]);
            scaled(&mut data, 1, word(bitmap.body), x, y, (sw, w as i32), (sh, h as i32));
            data.extend([64, 0, 0, 0]);
            emit(extra, SPRITE, &data);
            Ok(id)
        };
        // The outer placement expects the main menu's top-left origin (0, 2.3).
        // Reproduce v8 exactly when validating an existing installation.
        let (ax, ay) = if version == 8 { (-18, -23) } else { (0, 2) };
        (
            brush("MENU_Cursor_06", 996, 232, 0, 8, 428, 71)?,
            brush("MENU_Arrow", 72, 94, ax, ay, 36, 47)?,
        )
    } else {
        (
            asset("MENU_Cursor_03", &[0xc5, 0, 0, 0x80, 0, 0x27, 0xf8, 0xaf])?,
            asset("MENU_Arrow", &[0xc5, 0, 0, 0x80, 0, 0x1c, 2, 0xe0])?,
        )
    };
    let mut caps = HashMap::new();
    let (dx, dy) = if picker { (-526, -110) } else { (0, 0) };
    for group in 0..match version {
        5 => 10,
        6 => 11,
        _ => PANELS,
    } {
        let id = allocate()?;
        let mut sprite = id.to_le_bytes().to_vec();
        sprite.extend([1, 0]);
        for (i, f) in fields.iter().enumerate() {
            if f.panel as usize != group {
                continue;
            }
            let c = f.cell;
            let depth = i as u16 + 1;
            let x = 150 + c.x;
            let y = c.y - 190;
            match f.style {
                Backdrop::Ink => scaled(&mut sprite, depth, ink, x + c.w / 2, y + 18, (c.w - 10, 683), (40, 66)),
                Backdrop::Cap => {
                    let dims = (c.w - 16, f.height() - 2);
                    let shape = match caps.entry(dims) {
                        std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                        std::collections::hash_map::Entry::Vacant(e) => {
                            let n = allocate()?;
                            keycap(extra, n, dims.0, dims.1);
                            *e.insert(n)
                        }
                    };
                    scaled(&mut sprite, depth, shape, x + 8, y, (1, 1), (1, 1));
                }
                Backdrop::None => (),
            }
        }
        // MENU_Arrow faces left by default.
        if group == Panel::Pair as usize {
            scaled(&mut sprite, 100, arrow, 522 + dx, -22 + dy, (-20, 36), (31, 47));
        }
        if group == Panel::Triple as usize {
            for (i, x) in [402, 642].into_iter().enumerate() {
                scaled(
                    &mut sprite,
                    100 + i as u16,
                    arrow,
                    x + dx,
                    -22 + dy,
                    (-20, 36),
                    (31, 47),
                );
            }
        }
        sprite.extend([64, 0, 0, 0]);
        emit(extra, SPRITE, &sprite);
        place(
            paper,
            (if picker { 50 } else { 44 }) + group as u16,
            id,
            0,
            0,
            &format!("BIBack{group}"),
        )?;
    }
    ensure!(fields.len() < 100, "too many guide fields");
    for (i, f) in fields.iter().enumerate() {
        let c = f.cell;
        if f.accent() {
            let id = allocate()?;
            let mut sprite = id.to_le_bytes().to_vec();
            sprite.extend([1, 0]);
            scaled(
                &mut sprite,
                1,
                red,
                150 + c.x + 4,
                c.y - 195,
                (c.w - 8, 428),
                (f.height() + 2, 71),
            );
            sprite.extend([64, 0, 0, 0]);
            emit(extra, SPRITE, &sprite);
            place(
                paper,
                (if picker { 64 } else { 60 }) + i as u16,
                id,
                0,
                0,
                &format!("BIFocus{i}"),
            )?;
        }
        let mut c = c;
        if !legacy {
            // GFx aligns to the font ascent. Offset the glyphs, leaving hit boxes intact.
            c.y += match f.style {
                Backdrop::Cap if c.size >= 28 => 7,
                Backdrop::Cap | Backdrop::Ink => 4,
                Backdrop::None => 0,
            };
        }
        text_cell(extra, paper, allocate()?, 160 + i as u16, &c, &format!("BI{i}"))?;
    }
    Ok(())
}

fn scaled(out: &mut Vec<u8>, depth: u16, id: u16, x: i32, y: i32, sx: (i32, i32), sy: (i32, i32)) {
    let mut p = vec![6];
    p.extend(depth.to_le_bytes());
    p.extend(id.to_le_bytes());
    let mut m = Bits::default();
    m.push(1, 1);
    m.push(5, 18);
    for (a, b) in [sx, sy] {
        m.push(18, a * 65536 / b);
    }
    m.push(1, 0);
    m.push(5, 16);
    m.push(16, x * 20);
    m.push(16, y * 20);
    p.extend(m.0);
    emit(out, PLACE, &p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "set BI_MENU_INPUTS to a local main menu"]
    fn occupied_last_character() -> Result<()> {
        let mut file = std::fs::read(std::env::var_os("BI_MENU_INPUTS").context("missing fixture")?)?;
        let start = 12 + (5 + 4 * (file[8] >> 3) as usize).div_ceil(8);
        let mut extra = Vec::new();
        emit(&mut extra, SPRITE, &[255, 255, 1, 0, 64, 0, 0, 0]);
        let end = u32::from_le_bytes(file[4..8].try_into()?) + extra.len() as u32;
        file.splice(start..start, extra);
        file[4..8].copy_from_slice(&end.to_le_bytes());
        let patched = transform(&file, true)?;
        assert!(transform(&patched, true)? == patched);
        assert!(transform(&patched, false)? == file);
        Ok(())
    }
}
