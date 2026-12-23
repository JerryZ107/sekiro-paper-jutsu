//! Sekiro 1.06 PlayerCount/Soul. Only the renderer sees our temporary frame.
use crate::{hook_target_ready, hook_util, inventory};
use anyhow::{Result, ensure};
use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicPtr, Ordering},
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

type Update = unsafe extern "system" fn(*mut c_void, f32, *const u8);
static ORIGINAL: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static REPORTED: AtomicBool = AtomicBool::new(false);

const UPDATE: usize = 0xd4fc80;
const COUNTER: usize = 0xf0;
const ITEM_VISIBLE: usize = 0x158 + 0xb0;
const ROW: usize = 0x14;
const FADE: usize = ROW * 2;

pub fn install() -> Result<()> {
    let base = unsafe { GetModuleHandleW(None)? }.0 as usize;
    // Validate the sole call site, the Item_Bottom data source and its fade byte
    // as well as the detour target. A different layout must stay vanilla.
    for (offset, bytes) in [
        (
            UPDATE,
            &b"\x48\x89\x5c\x24\x08\x48\x89\x74\x24\x10\x57\x48\x83\xec\x30\x41\x0f\xb6\x50\x28"[..],
        ),
        (
            0xd4feff,
            b"\x4c\x8d\x87\xf0\x00\x00\x00\x0f\x28\xce\x48\x8d\x8e\x70\x50\x00\x00\xe8\x6b\xfd\xff\xff",
        ),
        (
            0xd500bd,
            b"\x4c\x8d\x87\x58\x01\x00\x00\x0f\x28\xce\x48\x8d\x8e\xd0\x17\x00\x00\xe8\xed\x05\x00\x00",
        ),
        (0xd5072d, b"\x41\x0f\xb6\xa8\xb0\x00\x00\x00"),
    ] {
        ensure!(
            hook_target_ready(base + offset, bytes),
            "unexpected HUD code at {offset:#x}"
        );
    }
    let original = hook_util::create_hook_with_retry((base + UPDATE) as _, update as _, "emblem HUD", false)?;
    ORIGINAL.store(original, Ordering::Release);
    Ok(())
}

#[repr(C, align(4))]
#[derive(Clone, Copy)]
struct Frame([u8; FADE + 4]);

fn needs_counter(frame: &Frame, hud: u8, item: u8) -> bool {
    hud == 1 && item == 1 && (frame.0[FADE] == 0 || frame.0[0] == 0)
}

fn reveal(mut frame: Frame, normal: u16, temporary: u16) -> Frame {
    frame.0[FADE] = 1;
    for (offset, value) in [(0, normal), (ROW, temporary)] {
        frame.0[offset] = u8::from(offset == 0 || value != 0);
        frame.0[offset + 4..offset + 8].copy_from_slice(&i32::from(value).to_le_bytes());
    }
    frame
}

unsafe extern "system" fn update(this: *mut c_void, dt: f32, data: *const u8) {
    // D4FEFF passes &hud[0xf0]. The native update reads two rows and
    // a fade flag synchronously. No game pointer escapes this call.
    unsafe {
        let original: Update = std::mem::transmute(ORIGINAL.load(Ordering::Acquire));
        let hud = data.sub(COUNTER);
        let frame = data.cast::<Frame>().read_unaligned();
        if needs_counter(&frame, *hud, *hud.add(ITEM_VISIBLE))
            && let Some(stock) = inventory::read_paper_stock()
        {
            let shown = reveal(frame, stock.normal, stock.temp);
            if !REPORTED.swap(true, Ordering::Relaxed) {
                log::warn!(
                    "emblem HUD: showing hidden counter, normal={} temporary={}",
                    stock.normal,
                    stock.temp
                );
            }
            original(this, dt, shown.0.as_ptr());
        } else {
            original(this, dt, data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_item_and_hud_without_overriding_native_display() {
        let mut f = Frame([0; 44]);
        assert!(needs_counter(&f, 1, 1));
        assert!(!needs_counter(&f, 0, 1));
        assert!(!needs_counter(&f, 1, 0));
        f.0[FADE] = 1;
        assert!(needs_counter(&f, 1, 1));
        f.0[0] = 1;
        assert!(!needs_counter(&f, 1, 1));
    }

    #[test]
    fn empty_and_nonempty_counts_keep_effects_and_source() {
        let mut f = Frame([0; 44]);
        f.0[16] = 1;
        let empty = reveal(f, 0, 0);
        assert_eq!((empty.0[0], empty.0[20], empty.0[40]), (1, 0, 1));
        let full = reveal(f, 28, 5);
        assert_eq!(&full.0[4..8], &28i32.to_le_bytes());
        assert_eq!(&full.0[24..28], &5i32.to_le_bytes());
        assert_eq!((full.0[16], full.0[20], f.0[0], f.0[40]), (1, 1, 0, 0));
    }
}
