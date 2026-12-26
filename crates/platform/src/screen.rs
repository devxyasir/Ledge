//! A picture of the whole screen, for the screen agent. Captured with
//! GDI into the same `Pixels` every other picture here uses, shrunk by
//! the caller, sent to the model the user chose, and never written to
//! disk by Ledge. Nothing captures while the screen agent is off: the
//! shell only calls this inside a task the user started.
use crate::image::{from_hbitmap, Pixels};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The whole virtual screen (every monitor together), or `None` when
/// Windows will not hand it over, e.g. on a secure desktop. The caller
/// says so plainly and carries on with words only.
pub fn capture() -> Option<Pixels> {
    unsafe {
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (w, h) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
            return None;
        }
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let mut out = None;
        if !mem.is_invalid() && !bmp.is_invalid() {
            let old = SelectObject(mem, bmp.into());
            // CAPTUREBLT so layered windows are in the picture too.
            if BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY | CAPTUREBLT).is_ok() {
                // Unselect before reading the bits back.
                SelectObject(mem, old);
                out = from_hbitmap(bmp);
            } else {
                SelectObject(mem, old);
            }
        }
        if !bmp.is_invalid() {
            let _ = DeleteObject(bmp.into());
        }
        if !mem.is_invalid() {
            let _ = DeleteDC(mem);
        }
        ReleaseDC(None, screen);
        let mut p = out?;
        // GDI leaves alpha at zero; the screen is not transparent.
        for q in p.bgra.as_chunks_mut::<4>().0 {
            q[3] = 255;
        }
        Some(p)
    }
}
