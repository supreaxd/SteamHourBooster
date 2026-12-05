use eframe::egui::{self, Context, Rect};
use crate::data::CustomThemeColors;

#[derive(Clone, Copy, PartialEq)]
pub struct SidebarLensReport {
    pub key: u64,
    pub rect: Rect,
    pub clip: Rect,
}

const SIDEBAR_LENS_ID: &str = "hyperglass_sidebar_lens";

/// Records the active sidebar item rect so the real GPU HyperGlass engine can place a sliding lens behind it.
pub fn report_sidebar_lens(ctx: &Context, key: u64, rect: Rect, clip: Rect) {
    ctx.data_mut(|d| {
        d.insert_temp(
            egui::Id::new(SIDEBAR_LENS_ID),
            Some(SidebarLensReport { key, rect, clip }),
        );
    });
}

/// Clears any recorded sidebar lens for the current frame.
pub fn clear_sidebar_lens_report(ctx: &Context) {
    ctx.data_mut(|d| {
        d.insert_temp::<Option<SidebarLensReport>>(egui::Id::new(SIDEBAR_LENS_ID), None);
    });
}

#[cfg(target_os = "windows")]
mod host_win32 {
    use std::ffi::c_void;
    use std::sync::Once;

    static CLASS_ONCE: Once = Once::new();

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: isize,
    }

    extern "system" {
        fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: isize,
            menu: isize,
            instance: isize,
            param: *const c_void,
        ) -> isize;
        fn DestroyWindow(hwnd: isize) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
        fn GetModuleHandleW(name: *const u16) -> isize;
    }

    pub fn create_glass_host_window() -> isize {
        const WS_POPUP: u32 = 0x8000_0000;
        const WS_DISABLED: u32 = 0x0800_0000;
        const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
        const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
        const WS_EX_NOREDIRECTIONBITMAP: u32 = 0x0020_0000;
        const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

        let cls: Vec<u16> = "SupBoostHyperGlassHost\0".encode_utf16().collect();
        let title: Vec<u16> = "SupBoostGlass\0".encode_utf16().collect();
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            CLASS_ONCE.call_once(|| {
                let wc = WndClassExW {
                    cb_size: std::mem::size_of::<WndClassExW>() as u32,
                    style: 0,
                    lpfn_wnd_proc: DefWindowProcW,
                    cb_cls_extra: 0,
                    cb_wnd_extra: 0,
                    h_instance: hinst,
                    h_icon: 0,
                    h_cursor: 0,
                    hbr_background: 0,
                    lpsz_menu_name: std::ptr::null(),
                    lpsz_class_name: cls.as_ptr(),
                    h_icon_sm: 0,
                };
                let _ = RegisterClassExW(&wc);
            });

            // Unowned borderless DirectComposition host window placed directly behind main_hwnd.
            let hwnd = CreateWindowExW(
                WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                cls.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_DISABLED,
                0,
                0,
                100,
                100,
                0,
                0,
                hinst,
                std::ptr::null(),
            );
            if hwnd != 0 {
                crate::ui::theme::set_win11_rounded_corners(hwnd);
            }
            hwnd
        }
    }

    pub fn destroy_glass_host_window(hwnd: isize) {
        if hwnd != 0 {
            unsafe {
                if IsWindow(hwnd) != 0 {
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
    }

    pub fn is_valid_window(hwnd: isize) -> bool {
        hwnd != 0 && unsafe { IsWindow(hwnd) != 0 }
    }
}

/// Hosts the real `rf-glass` (D3D11 + DirectComposition + `glass.hlsl`) engine on an unowned
/// `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE` host window pinned
/// 1 step immediately behind SteamBooster's transparent OpenGL UI window.
///
/// Why a dedicated host HWND directly behind `main_hwnd`:
/// - `eframe` renders its UI via OpenGL/WGL (`with_transparent(true)`), whereas `rf-glass` renders
///   DirectComposition (`CreateTargetForHwnd(..., false)`). Attaching `rf-glass` directly to an OpenGL
///   HWND hides the OpenGL framebuffer under DWM.
/// - Pinning `glass_hwnd` immediately behind `main_hwnd` via `SetWindowPos(glass_hwnd, main_hwnd, ...)`
///   on `WM_WINDOWPOSCHANGED` + excluding `main_hwnd` via `glass::exclude_from_capture(main_hwnd, true)`
///   puts SteamBooster's crisp transparent UI directly on top of the live GPU-refracted glass and
///   guarantees `main_hwnd`'s own menu is never captured or smeared.
pub struct DesktopBackdrop {
    main_hwnd: Option<isize>,
    glass_hwnd: Option<isize>,
    attached: bool,
    last_look: Option<(u8, u8, u8, u8)>,
    last_freeze: Option<bool>,
    last_dark: Option<bool>,
    #[cfg(target_os = "windows")]
    last_lens_sent: Option<(u64, [i32; 4], [i32; 4])>,
    #[cfg(target_os = "windows")]
    last_logged_state: Option<String>,
}

impl Drop for DesktopBackdrop {
    fn drop(&mut self) {
        self.release();
        #[cfg(target_os = "windows")]
        self.destroy_glass_host();
    }
}

#[cfg(target_os = "windows")]
impl DesktopBackdrop {
    /// Explicitly take and destroy the glass host window. Used on app exit to prevent
    /// any leftover thin border/shadow from lingering on screen after close.
    pub fn destroy_glass_host(&mut self) {
        if let Some(gh) = self.glass_hwnd.take() {
            crate::ui::theme::set_glass_host_sync(0, false);
            host_win32::destroy_glass_host_window(gh);
        }
    }
}

impl DesktopBackdrop {
    pub fn new() -> Self {
        Self {
            main_hwnd: None,
            glass_hwnd: None,
            attached: false,
            last_look: None,
            last_freeze: None,
            last_dark: None,
            #[cfg(target_os = "windows")]
            last_lens_sent: None,
            #[cfg(target_os = "windows")]
            last_logged_state: None,
        }
    }

    #[cfg(target_os = "windows")]
    pub fn release(&mut self) {
        if let Some(gh) = self.glass_hwnd {
            if self.attached {
                crate::glass::set_lens(gh, 0, None, false);
                crate::glass::detach(gh);
                crate::glass::set_companion_hwnd(gh, None);
            }
            crate::ui::theme::set_glass_host_sync(gh, false);
            // Explicitly hide the glass host window so no border/shadow leaks behind
            unsafe {
                extern "system" {
                    fn IsWindowVisible(hwnd: isize) -> i32;
                    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
                }
                const SW_HIDE: i32 = 0;
                if IsWindowVisible(gh) != 0 {
                    let _ = ShowWindow(gh, SW_HIDE);
                }
            }
        }
        if let Some(mh) = self.main_hwnd {
            crate::glass::exclude_from_capture(mh, false);
            crate::ui::theme::sync_glass_host_now(mh);
        }
        self.main_hwnd = None;
        self.attached = false;
        self.last_dark = None;
        self.last_lens_sent = None;
        self.last_logged_state = None;
    }

    #[cfg(not(target_os = "windows"))]
    pub fn release(&mut self) {
        self.main_hwnd = None;
        self.glass_hwnd = None;
        self.attached = false;
        self.last_dark = None;
    }

    #[cfg(target_os = "windows")]
    pub fn draw(&mut self, ctx: &Context, hwnd_opt: Option<isize>, colors: &CustomThemeColors) {
        let Some(main_hwnd) = hwnd_opt.filter(|&h| h != 0) else {
            return;
        };

        if self.glass_hwnd.is_some_and(|gh| !host_win32::is_valid_window(gh)) {
            self.glass_hwnd = None;
            self.attached = false;
        }
        let gh = match self.glass_hwnd {
            Some(h) => h,
            None => {
                let created = host_win32::create_glass_host_window();
                if created == 0 {
                    return;
                }
                self.glass_hwnd = Some(created);
                created
            }
        };

        let dark = (colors.surface[0] as u32 * 299 + colors.surface[1] as u32 * 587 + colors.surface[2] as u32 * 114) / 1000 < 128;

        let look_tuple = (colors.hg_frost, colors.hg_tint, colors.hg_refraction, colors.hg_saturation);
        if self.last_look != Some(look_tuple) {
            crate::glass::set_look(crate::glass::LookParams {
                frost: f32::from(colors.hg_frost),
                tint: f32::from(colors.hg_tint),
                refraction: f32::from(colors.hg_refraction),
                saturation: f32::from(colors.hg_saturation),
            });
            self.last_look = Some(look_tuple);
        }

        if self.last_freeze != Some(colors.hg_freeze_behind) {
            crate::glass::set_freeze_when_behind(colors.hg_freeze_behind);
            self.last_freeze = Some(colors.hg_freeze_behind);
        }

        if self.main_hwnd != Some(main_hwnd) {
            if let Some(old_m) = self.main_hwnd.replace(main_hwnd) {
                crate::glass::exclude_from_capture(old_m, false);
            }
            crate::glass::exclude_from_capture(main_hwnd, true);
            crate::glass::set_companion_hwnd(gh, Some(main_hwnd));
        }

        // Sync host bounds & Z-order directly behind main_hwnd BEFORE/WITH attach
        crate::ui::theme::set_glass_host_sync(gh, true);
        crate::ui::theme::sync_glass_host_now(main_hwnd);

        if !self.attached {
            if crate::glass::attach(gh, dark) {
                crate::glass::set_freezable(gh, true);
                crate::glass::set_companion_hwnd(gh, Some(main_hwnd));
                self.attached = true;
                self.last_dark = Some(dark);
            }
        } else if self.last_dark != Some(dark) {
            crate::glass::set_dark(gh, dark);
            self.last_dark = Some(dark);
        }

        if self.attached && matches!(crate::glass::state(gh), crate::glass::GlassState::Off) {
            if crate::glass::attach(gh, dark) {
                crate::glass::set_freezable(gh, true);
                crate::glass::set_companion_hwnd(gh, Some(main_hwnd));
                self.last_dark = Some(dark);
            }
        }

        let st = crate::glass::state(gh);
        let st_key = format!("{:?}/{:?}", st, crate::glass::capture_mode());
        if self.last_logged_state.as_deref() != Some(st_key.as_str()) {
            match &st {
                crate::glass::GlassState::Running => {
                    crate::logger::log_success(&format!(
                        "HyperGlass DirectComposition + D3D11 aktif ({:?})",
                        crate::glass::capture_mode()
                    ));
                }
                crate::glass::GlassState::Failed(why) => {
                    crate::logger::log_error(&format!("HyperGlass motoru hatası: {}", why));
                }
                _ => {}
            }
            self.last_logged_state = Some(st_key);
        }

        if ctx.input(|i| i.focused || i.pointer.hover_pos().is_some()) {
            crate::glass::pointer_over(gh);
        }

        // Apply active sidebar glass lens (slot 0) in device pixels relative to glass_hwnd client area
        let scale = ctx.pixels_per_point().max(0.5);
        let lens_report = ctx.data_mut(|d| {
            d.get_temp::<Option<SidebarLensReport>>(egui::Id::new(SIDEBAR_LENS_ID))
                .flatten()
        });
        if let Some(rep) = lens_report {
            if rep.rect.width() > 2.0 && rep.rect.height() > 2.0 && rep.clip.width() > 2.0 && rep.clip.height() > 2.0 {
                let to_dev = |r: Rect| -> [f32; 4] {
                    [
                        r.min.x * scale,
                        r.min.y * scale,
                        r.width() * scale,
                        r.height() * scale,
                    ]
                };
                let dr = to_dev(rep.rect);
                let dc = to_dev(rep.clip);
                let quantized = (
                    rep.key,
                    [dr[0].round() as i32, dr[1].round() as i32, dr[2].round() as i32, dr[3].round() as i32],
                    [dc[0].round() as i32, dc[1].round() as i32, dc[2].round() as i32, dc[3].round() as i32],
                );
                if self.last_lens_sent != Some(quantized) {
                    crate::glass::set_lens(
                        gh,
                        0,
                        Some(crate::glass::LensSpec {
                            key: rep.key,
                            rect: dr,
                            clip: dc,
                            radius: (8.0 * scale).min(dr[3] * 0.5),
                        }),
                        true,
                    );
                    self.last_lens_sent = Some(quantized);
                }
            }
        } else if self.last_lens_sent.is_some() {
            crate::glass::set_lens(gh, 0, None, false);
            self.last_lens_sent = None;
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn draw(&mut self, _ctx: &Context, _hwnd_opt: Option<isize>, _colors: &CustomThemeColors) {}
}
