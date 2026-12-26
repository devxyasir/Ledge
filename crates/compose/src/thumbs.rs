//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
//!
//! Registering a thumbnail with DWM is the slow part, so a picture that
//! leaves the screen is not unregistered: it is hidden and kept in a
//! pool, ready to be shown again the moment its card is hovered, with
//! no load-on-hover blank. The pool is capped (see [`POOL_CAP`]) and
//! evicts the least recently shown first; a pooled picture whose
//! source no longer answers, or whose source has changed size, is
//! dropped and registered afresh instead of being revived stale.
//! Nothing here runs on a timer: pictures move only when the shell
//! asks for a new set, which it does on every refresh while a panel
//! is open, so an open panel's pictures stay current.
use ledge_shapes::{rect, Rect};
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::*;
use windows_numerics::Matrix3x2;

/// How many hidden registrations are retained for reuse, mirroring
/// `ledge_core::preview::POOL_CAP` (this crate cannot depend on core).
/// The cap is the memory bound: a registration holds no pixel copy in
/// our process (DWM shares the source window's surface, and for a
/// minimised window shows its last frame), but each retained one
/// keeps a DWM thumbnail, a composition visual and clip, and the
/// source surface alive in DWM. Pictures on screen are not counted;
/// when a panel closes, only the most recently shown `POOL_CAP`
/// survive in the pool.
const POOL_CAP: usize = 24;

type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square.
fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    host: IDCompositionVisual2,
    _target: IDCompositionTarget,
}

pub struct Thumbs {
    win: HWND,
    tree: Option<Tree>,
    shown: Vec<Pic>,
    /// Hidden registrations kept for reuse, least recently shown
    /// first. A pooled picture is invisible: its visual is out of the
    /// tree, or its plain thumbnail is marked not visible.
    pool: Vec<Pic>,
}

struct Pic {
    source: isize,
    /// The place it was given, and the part of it that it fills.
    at: Rect,
    fills: Rect,
    k: f32,
    /// The source window's size when this was registered. A pooled
    /// picture is only revived while the source still reports this
    /// size; a resize means the registered source rectangle is stale.
    size: (i32, i32),
    id: isize,
    /// Only with rounded corners: the visual in the tree, and its
    /// clip, whose corner radius follows the fit.
    page: Option<(IDCompositionVisual2, IDCompositionRectangleClip)>,
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), tree: None, shown: vec![], pool: vec![] }
    }
    fn tree(&mut self) -> Option<&Tree> {
        if self.tree.is_none() {
            self.tree = unsafe {
                (|| -> Result<Tree> {
                    let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
                    let _target = dev.CreateTargetForHwnd(self.win, true)?;
                    let host = dev.CreateVisual()?;
                    _target.SetRoot(&host)?;
                    Ok(Tree { dev, host, _target })
                })()
                .ok()
            };
        }
        self.tree.as_ref()
    }
    /// Show exactly these windows at these places, in pixels of our window. Each is fitted inside its place.
    /// A window already shown is moved, one in the pool is revived, and only a
    /// window seen for the first time (or whose source changed size or closed)
    /// is registered now. The rest go back to the pool, hidden.
    pub fn show(&mut self, list: &[(isize, Rect)], radius: f32) {
        if self.shown.len() == list.len() && self.shown.iter().zip(list).all(|(a, b)| a.source == b.0 && a.at == b.1) {
            return;
        }
        let mut old = std::mem::take(&mut self.shown);
        for (source, at) in list {
            // Starting over makes it blink, so one that has only moved is moved,
            // and one pooled from an earlier hover is revived as it stands.
            let held = match old.iter().position(|p| p.source == *source) {
                Some(i) => Some((old.remove(i), false)),
                None => self.pool.iter().position(|p| p.source == *source).map(|i| (self.pool.remove(i), true)),
            };
            let pic = match held {
                // A shown picture is simply moved. A pooled one is only
                // revived while its source still answers at the size it
                // was registered at; a closed or resized source is
                // dropped below and registered afresh.
                Some((mut p, pooled)) if !pooled || p.still_current() => {
                    if pooled {
                        if let (Some((v, _)), Some(t)) = (&p.page, &self.tree) {
                            unsafe {
                                let _ = t.host.AddVisual(v, false, None);
                            }
                        }
                    }
                    p.fit(*at, radius);
                    Some(p)
                }
                Some((p, _)) => {
                    self.drop_pic(p);
                    self.add(*source, *at, radius)
                }
                None => self.add(*source, *at, radius),
            };
            self.shown.extend(pic);
        }
        for p in old {
            self.retain(p);
        }
        self.evict();
        self.commit();
    }
    /// Hide every picture, keeping the registrations pooled for the
    /// next hover instead of unregistering them.
    pub fn clear(&mut self) {
        if self.shown.is_empty() {
            return;
        }
        for p in std::mem::take(&mut self.shown) {
            self.retain(p);
        }
        self.evict();
        self.commit();
    }
    /// Put a picture away hidden, as the most recently shown in the pool.
    fn retain(&mut self, mut p: Pic) {
        p.hide(self.tree.as_ref());
        self.pool.push(p);
    }
    /// Drop the least recently shown pooled pictures past the cap.
    fn evict(&mut self) {
        while self.pool.len() > POOL_CAP {
            let p = self.pool.remove(0);
            self.drop_pic(p);
        }
    }
    fn commit(&self) {
        if let Some(t) = &self.tree {
            unsafe {
                let _ = t.dev.Commit();
            }
        }
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            if let (Some((v, _)), Some(t)) = (p.page, &self.tree) {
                let _ = t.host.RemoveVisual(&v);
            }
        }
    }
    fn add(&mut self, src: isize, at: Rect, radius: f32) -> Option<Pic> {
        let win = self.win;
        let source = HWND(src as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let (w, h) = (size.cx as f32, size.cy as f32);
            let k = (at.w / w).min(at.h / h).min(1.0);
            let q = at.center((w * k).round(), (h * k).round());
            let q = rect(q.x.round(), q.y.round(), q.w, q.h);
            let whole = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
            if let (Some(f), Some(t)) = (shared(), self.tree()) {
                const ENABLE_3D: u32 = 0x400_0000;
                let p = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                    rcDestination: whole,
                    rcSource: whole,
                    opacity: 255,
                    fVisible: true.into(),
                    ..Default::default()
                };
                let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                if f(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).is_ok() && !v.is_null() {
                    let v = IUnknown::from_raw(v);
                    if let Ok(page) = place(t, &v, q, k, (w, h), radius) {
                        let _ = DwmUnregisterThumbnail(plain);
                        return Some(Pic { source: src, at, fills: q, k, size: (size.cx, size.cy), id, page: Some(page) });
                    }
                    let _ = DwmUnregisterThumbnail(id);
                }
            }
            let p = Pic { source: src, at, fills: q, k, size: (size.cx, size.cy), id: plain, page: None };
            p.put();
            Some(p)
        }
    }
}

impl Pic {
    /// Whether the source still answers with the size this was
    /// registered at. A closed window, or one resized since, fails:
    /// the caller drops this and registers afresh.
    fn still_current(&self) -> bool {
        unsafe { DwmQueryThumbnailSourceSize(self.id).is_ok_and(|s| (s.cx, s.cy) == self.size) }
    }
    /// Fit the picture inside a new place, at whatever size that
    /// place is: a pooled picture revived into a different card (the
    /// switcher, a changed preview size) is refitted, not stretched.
    fn fit(&mut self, at: Rect, radius: f32) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        self.k = (at.w / w).min(at.h / h).min(1.0);
        let q = at.center((w * self.k).round(), (h * self.k).round());
        self.fills = rect(q.x.round(), q.y.round(), q.w, q.h);
        self.at = at;
        if let Some((_, clip)) = &self.page {
            let q = radius / self.k;
            unsafe {
                let _ = clip.SetTopLeftRadiusX2(q);
                let _ = clip.SetTopLeftRadiusY2(q);
                let _ = clip.SetTopRightRadiusX2(q);
                let _ = clip.SetTopRightRadiusY2(q);
                let _ = clip.SetBottomLeftRadiusX2(q);
                let _ = clip.SetBottomLeftRadiusY2(q);
                let _ = clip.SetBottomRightRadiusX2(q);
                let _ = clip.SetBottomRightRadiusY2(q);
            }
        }
        self.put();
    }
    /// Take the picture off the screen without unregistering it.
    fn hide(&mut self, tree: Option<&Tree>) {
        unsafe {
            match (&self.page, tree) {
                (Some((v, _)), Some(t)) => {
                    let _ = t.host.RemoveVisual(v);
                }
                (Some(_), None) => {}
                (None, _) => {
                    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE, fVisible: false.into(), ..Default::default() };
                    let _ = DwmUpdateThumbnailProperties(self.id, &p);
                }
            }
        }
    }
    fn put(&self) {
        let q = self.fills;
        unsafe {
            let _ = match &self.page {
                Some((v, _)) => v.SetTransform2(&Matrix3x2 { M11: self.k, M12: 0.0, M21: 0.0, M22: self.k, M31: q.x, M32: q.y }),
                None => {
                    let to = RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 };
                    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION, rcDestination: to, fVisible: true.into(), ..Default::default() };
                    DwmUpdateThumbnailProperties(self.id, &p)
                }
            };
        }
    }
}

fn place(t: &Tree, v: &IUnknown, at: Rect, k: f32, size: (f32, f32), radius: f32) -> Result<(IDCompositionVisual2, IDCompositionRectangleClip)> {
    unsafe {
        let v: IDCompositionVisual2 = v.cast()?;
        let clip = t.dev.CreateRectangleClip()?;
        clip.SetLeft2(0.0)?;
        clip.SetTop2(0.0)?;
        clip.SetRight2(size.0)?;
        clip.SetBottom2(size.1)?;
        let q = radius / k;
        clip.SetTopLeftRadiusX2(q)?;
        clip.SetTopLeftRadiusY2(q)?;
        clip.SetTopRightRadiusX2(q)?;
        clip.SetTopRightRadiusY2(q)?;
        clip.SetBottomLeftRadiusX2(q)?;
        clip.SetBottomLeftRadiusY2(q)?;
        clip.SetBottomRightRadiusX2(q)?;
        clip.SetBottomRightRadiusY2(q)?;
        let page = t.dev.CreateVisual()?;
        page.SetTransform2(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: at.x, M32: at.y })?;
        page.SetClip(&clip)?;
        page.AddVisual(&v, false, None)?;
        t.host.AddVisual(&page, false, None)?;
        Ok((page, clip))
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        // Really unregister everything, shown and pooled alike: the
        // pool is only for reuse while this overlay lives.
        for p in std::mem::take(&mut self.shown).into_iter().chain(std::mem::take(&mut self.pool)) {
            self.drop_pic(p);
        }
        self.commit();
    }
}
