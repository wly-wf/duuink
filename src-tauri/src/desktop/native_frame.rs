use tauri::{window::Color, Theme, WebviewWindow};

const STANDARD_WINDOW_LABELS: [&str; 3] = ["main", "settings", "add-provider"];

fn is_standard_window(label: &str) -> bool {
    STANDARD_WINDOW_LABELS.contains(&label)
}

/// The floating translation window uses a transparent host surface so CSS can
/// render softer, anti-aliased custom corner radii (> Windows 11's fixed 8px
/// DWMWCP_ROUND) paired with a concentric soft drop shadow.
fn is_floating_rounded_window(label: &str) -> bool {
    label == "main"
}

pub(crate) fn standard_window_background(dark: bool) -> Color {
    if dark {
        Color(23, 22, 21, 255)
    } else {
        Color(253, 252, 250, 255)
    }
}

pub(crate) fn window_uses_dark_theme(window: &WebviewWindow) -> bool {
    matches!(window.theme(), Ok(Theme::Dark))
}

#[cfg(target_os = "windows")]
const APP_ICON_RESOURCE_ID: u16 = 32512;

#[cfg(target_os = "windows")]
fn apply_windows_window_icons(hwnd: windows::Win32::Foundation::HWND) {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::{HINSTANCE, LPARAM, WPARAM},
            System::LibraryLoader::GetModuleHandleW,
            UI::{
                HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
                WindowsAndMessaging::{
                    LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR,
                    LR_SHARED, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, WM_SETICON,
                },
            },
        },
    };

    let Ok(module) = (unsafe { GetModuleHandleW(PCWSTR::null()) }) else {
        return;
    };
    let hinstance = Some(HINSTANCE(module.0));
    let resource = PCWSTR(APP_ICON_RESOURCE_ID as usize as *const u16);
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);

    // Load DPI-matched native icons directly from the embedded ICO resource.
    // Tauri's runtime only sets ICON_SMALL via tao's CreateIcon path, leaving
    // ICON_BIG unset and causing blurry upscaled taskbar icons on Windows 11.
    let big_w = unsafe { GetSystemMetricsForDpi(SM_CXICON, dpi) }.max(32);
    let big_h = unsafe { GetSystemMetricsForDpi(SM_CYICON, dpi) }.max(32);
    if let Ok(handle) = unsafe {
        LoadImageW(
            hinstance,
            resource,
            IMAGE_ICON,
            big_w,
            big_h,
            LR_DEFAULTCOLOR | LR_SHARED,
        )
    } {
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(handle.0 as isize)),
            );
        }
    }

    let small_w = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }.max(16);
    let small_h = unsafe { GetSystemMetricsForDpi(SM_CYSMICON, dpi) }.max(16);
    if let Ok(handle) = unsafe {
        LoadImageW(
            hinstance,
            resource,
            IMAGE_ICON,
            small_w,
            small_h,
            LR_DEFAULTCOLOR | LR_SHARED,
        )
    } {
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(handle.0 as isize)),
            );
        }
    }
}

#[cfg(target_os = "windows")]
const STANDARD_FRAME_SUBCLASS_ID: usize = 0x4149_5452;

const STYLE_WS_POPUP: u32 = 0x8000_0000;
const STYLE_WS_CAPTION: u32 = 0x00C0_0000;
const STYLE_WS_SYSMENU: u32 = 0x0008_0000;
const STYLE_WS_CLIPCHILDREN: u32 = 0x0200_0000;

fn custom_frame_window_style(current: u32) -> u32 {
    (current & !STYLE_WS_POPUP) | STYLE_WS_CAPTION | STYLE_WS_SYSMENU | STYLE_WS_CLIPCHILDREN
}

fn effective_work_bounds(
    work: (i32, i32, i32, i32),
    monitor: (i32, i32, i32, i32),
) -> (i32, i32, i32, i32) {
    let (wl, wt, wr, mut wb) = work;
    let (ml, mt, mr, mb) = monitor;
    // When the taskbar is set to auto-hide, rcWork equals rcMonitor.
    // Leaving a 1px edge keeps the auto-hide taskbar trigger reachable.
    if wl == ml && wt == mt && wr == mr && wb == mb && wb > wt + 1 {
        wb -= 1;
    }
    (wl, wt, wr, wb)
}

fn maximized_minmax_bounds(
    work: (i32, i32, i32, i32),
    monitor: (i32, i32, i32, i32),
) -> ((i32, i32), (i32, i32)) {
    let (wl, wt, wr, wb) = effective_work_bounds(work, monitor);
    let (ml, mt, _, _) = monitor;
    ((wl - ml, wt - mt), ((wr - wl).max(1), (wb - wt).max(1)))
}

fn clamp_maximized_client_rect(
    rect: (i32, i32, i32, i32),
    work: (i32, i32, i32, i32),
) -> (i32, i32, i32, i32) {
    let (rl, rt, rr, rb) = rect;
    let (wl, wt, wr, wb) = work;
    let left = rl.max(wl);
    let top = rt.max(wt);
    let right = rr.min(wr).max(left);
    let bottom = rb.min(wb).max(top);
    (left, top, right, bottom)
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn standard_frame_subclass_proc(
    hwnd: windows::Win32::Foundation::HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
    subclass_id: usize,
    _reference_data: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::{
        Foundation::{LRESULT, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass},
            WindowsAndMessaging::{
                IsZoomed, MINMAXINFO, NCCALCSIZE_PARAMS, WM_DPICHANGED, WM_GETMINMAXINFO,
                WM_NCCALCSIZE, WM_NCDESTROY,
            },
        },
    };

    if message == WM_GETMINMAXINFO {
        let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        if lparam.0 != 0 {
            let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
                let ((max_x, max_y), (max_w, max_h)) = maximized_minmax_bounds(
                    (
                        info.rcWork.left,
                        info.rcWork.top,
                        info.rcWork.right,
                        info.rcWork.bottom,
                    ),
                    (
                        info.rcMonitor.left,
                        info.rcMonitor.top,
                        info.rcMonitor.right,
                        info.rcMonitor.bottom,
                    ),
                );
                let mmi = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
                mmi.ptMaxPosition.x = max_x;
                mmi.ptMaxPosition.y = max_y;
                mmi.ptMaxSize.x = max_w;
                mmi.ptMaxSize.y = max_h;
                mmi.ptMaxTrackSize.x = mmi.ptMaxTrackSize.x.max(max_w);
                mmi.ptMaxTrackSize.y = mmi.ptMaxTrackSize.y.max(max_h);
            }
        }
        return result;
    }

    // Tao reserves the full resize-frame thickness on every side when an
    // undecorated window has a shadow, and WS_CAPTION would otherwise reserve a
    // native title bar. Returning 0 for WM_NCCALCSIZE lets the client occupy the
    // full window while keeping DWM shadow and native maximize/restore
    // animations intact. When maximized, clamp the proposed client rect to the
    // monitor work area so any invisible resize-frame overhang never clips the
    // topbar or edges.
    if message == WM_NCCALCSIZE {
        if lparam.0 != 0 && unsafe { IsZoomed(hwnd) }.as_bool() {
            let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
                let work = effective_work_bounds(
                    (
                        info.rcWork.left,
                        info.rcWork.top,
                        info.rcWork.right,
                        info.rcWork.bottom,
                    ),
                    (
                        info.rcMonitor.left,
                        info.rcMonitor.top,
                        info.rcMonitor.right,
                        info.rcMonitor.bottom,
                    ),
                );
                let rect = if wparam.0 != 0 {
                    let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
                    &mut params.rgrc[0]
                } else {
                    unsafe { &mut *(lparam.0 as *mut RECT) }
                };
                let (left, top, right, bottom) = clamp_maximized_client_rect(
                    (rect.left, rect.top, rect.right, rect.bottom),
                    work,
                );
                rect.left = left;
                rect.top = top;
                rect.right = right;
                rect.bottom = bottom;
            }
        }
        return LRESULT(0);
    }

    if message == WM_DPICHANGED {
        apply_windows_window_icons(hwnd);
    }

    if message == WM_NCDESTROY {
        let _ = unsafe {
            RemoveWindowSubclass(hwnd, Some(standard_frame_subclass_proc), subclass_id)
        };
    }

    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

#[cfg(target_os = "windows")]
fn apply_windows_floating_rounded_frame(window: &WebviewWindow, dark: bool) -> Result<(), String> {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    };

    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    apply_windows_window_icons(hwnd);

    let border_color = DWMWA_COLOR_NONE;
    let corner_preference = DWMWCP_DONOTROUND;
    let immersive_dark = i32::from(dark);

    unsafe {
        // Keep DWM from clipping the transparent shadow gutter to 8px or
        // painting a native border around the transparent HWND.
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            std::ptr::from_ref(&border_color).cast(),
            std::mem::size_of_val(&border_color) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&corner_preference).cast(),
            std::mem::size_of_val(&corner_preference) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            std::ptr::from_ref(&immersive_dark).cast(),
            std::mem::size_of_val(&immersive_dark) as u32,
        );
    }

    Ok(())
}

#[cfg(target_os = "windows")]
fn apply_windows_custom_frame(window: &WebviewWindow, dark: bool) -> Result<(), String> {
    use windows::Win32::{
        Graphics::Dwm::{
            DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_BORDER_COLOR,
            DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE, DWMWA_TRANSITIONS_FORCEDISABLED,
            DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        },
        UI::{
            Controls::MARGINS,
            Shell::SetWindowSubclass,
            WindowsAndMessaging::{
                GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            },
        },
    };

    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    apply_windows_window_icons(hwnd);
    if window.label() == "add-provider" {
        // This reused window reloads immediately after hiding. Do not let DWM
        // animate its old surface while the WebView is being reset.
        let disable_transitions = 1_i32; // Win32 BOOL is a 32-bit integer.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                std::ptr::from_ref(&disable_transitions).cast(),
                std::mem::size_of_val(&disable_transitions) as u32,
            )
        }
        .map_err(|error| error.to_string())?;
    }
    if !unsafe {
        SetWindowSubclass(
            hwnd,
            Some(standard_frame_subclass_proc),
            STANDARD_FRAME_SUBCLASS_ID,
            0,
        )
    }
    .as_bool()
    {
        return Err("Could not install the custom Windows frame handler.".into());
    }

    // Undecorated tao windows drop WS_CAPTION, which causes DWM to skip its
    // native maximize/restore transition animations. Restoring WS_CAPTION +
    // WS_SYSMENU (while WM_NCCALCSIZE removes the native title bar) and
    // WS_CLIPCHILDREN (preventing parent repaints over WebView2) restores smooth
    // Windows 10/11 transitions without drawing a native caption bar.
    let current_style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    let target_style = custom_frame_window_style(current_style);
    if target_style != current_style {
        unsafe { SetWindowLongW(hwnd, GWL_STYLE, target_style as i32) };
    }

    // A one-pixel extended DWM frame is the documented way to retain the native
    // shadow for a custom frame. DWMWCP_ROUND keeps the Windows 11 system radius,
    // while COLOR_NONE removes only its visible border stroke.
    let margins = MARGINS {
        cxLeftWidth: 1,
        cxRightWidth: 1,
        cyTopHeight: 1,
        cyBottomHeight: 1,
    };
    unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) }
        .map_err(|error| error.to_string())?;

    let border_color = DWMWA_COLOR_NONE;
    let corner_preference = DWMWCP_ROUND;
    let immersive_dark = i32::from(dark);
    let background = standard_window_background(dark);
    let caption_color = u32::from(background.0)
        | (u32::from(background.1) << 8)
        | (u32::from(background.2) << 16);

    unsafe {
        // These attributes are available on Windows 11. The extended custom
        // frame above remains valid on earlier Windows versions, so unsupported
        // cosmetic attributes are intentionally best-effort.
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            std::ptr::from_ref(&border_color).cast(),
            std::mem::size_of_val(&border_color) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            std::ptr::from_ref(&caption_color).cast(),
            std::mem::size_of_val(&caption_color) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            std::ptr::from_ref(&immersive_dark).cast(),
            std::mem::size_of_val(&immersive_dark) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&corner_preference).cast(),
            std::mem::size_of_val(&corner_preference) as u32,
        );
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        )
    }
    .map_err(|error| error.to_string())?;

    Ok(())
}

#[cfg(target_os = "windows")]
pub(crate) fn set_window_maximized(window: &WebviewWindow, maximize: bool) -> Result<(), String> {
    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::{PostMessageW, SC_MAXIMIZE, SC_RESTORE, WM_SYSCOMMAND},
    };

    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    let command = if maximize { SC_MAXIMIZE } else { SC_RESTORE };
    unsafe { PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0)) }
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "windows")]
fn update_windows_appearance_attributes(window: &WebviewWindow, dark: bool) -> Result<(), String> {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };

    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    let immersive_dark = i32::from(dark);
    let background = standard_window_background(dark);
    let caption_color = u32::from(background.0)
        | (u32::from(background.1) << 8)
        | (u32::from(background.2) << 16);

    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            std::ptr::from_ref(&caption_color).cast(),
            std::mem::size_of_val(&caption_color) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            std::ptr::from_ref(&immersive_dark).cast(),
            std::mem::size_of_val(&immersive_dark) as u32,
        );
    }

    Ok(())
}

pub(crate) fn update_standard_window_appearance(
    window: &WebviewWindow,
    dark: bool,
    follow_system: bool,
) -> Result<(), String> {
    if !is_standard_window(window.label()) {
        return Err(format!(
            "window {} is not a standard application window",
            window.label()
        ));
    }

    let background = if is_floating_rounded_window(window.label()) {
        Color(0, 0, 0, 0)
    } else {
        standard_window_background(dark)
    };
    window
        .set_background_color(Some(background))
        .map_err(|error| error.to_string())?;
    window
        .set_theme(if follow_system {
            None
        } else {
            Some(if dark { Theme::Dark } else { Theme::Light })
        })
        .map_err(|error| error.to_string())?;

    #[cfg(target_os = "windows")]
    {
        let native_window = window.clone();
        window
            .run_on_main_thread(move || {
                if let Err(error) = update_windows_appearance_attributes(&native_window, dark) {
                    eprintln!("Could not update the custom Windows appearance: {error}");
                }
            })
            .map_err(|error| error.to_string())?;
    }

    Ok(())
}

pub(crate) fn configure_standard_window_frame(
    window: &WebviewWindow,
    dark: bool,
    follow_system: bool,
) -> Result<(), String> {
    if !is_standard_window(window.label()) {
        return Err(format!(
            "window {} is not a standard application window",
            window.label()
        ));
    }

    let floating_rounded = is_floating_rounded_window(window.label());
    window
        .set_decorations(false)
        .map_err(|error| error.to_string())?;
    window
        .set_shadow(!floating_rounded)
        .map_err(|error| error.to_string())?;
    window
        .set_background_color(Some(if floating_rounded {
            Color(0, 0, 0, 0)
        } else {
            standard_window_background(dark)
        }))
        .map_err(|error| error.to_string())?;
    window
        .set_theme(if follow_system {
            None
        } else {
            Some(if dark { Theme::Dark } else { Theme::Light })
        })
        .map_err(|error| error.to_string())?;

    #[cfg(target_os = "windows")]
    {
        let native_window = window.clone();
        window
            .run_on_main_thread(move || {
                let result = if floating_rounded {
                    apply_windows_floating_rounded_frame(&native_window, dark)
                } else {
                    apply_windows_custom_frame(&native_window, dark)
                };
                if let Err(error) = result {
                    eprintln!("Could not apply the custom Windows frame: {error}");
                }
            })
            .map_err(|error| error.to_string())?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_frame_is_limited_to_standard_application_windows() {
        for label in STANDARD_WINDOW_LABELS {
            assert!(is_standard_window(label));
        }
        assert!(!is_standard_window("selection-float"));
        assert!(!is_standard_window("future-overlay"));
    }

    #[test]
    fn main_window_uses_transparent_floating_rounded_shell() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
        let main = &config["app"]["windows"][0];

        assert_eq!(main["label"], "main");
        assert_eq!(main["decorations"], false);
        assert_eq!(main["shadow"], false);
        assert_eq!(main["transparent"], true);
        assert!(is_floating_rounded_window("main"));
        assert!(!is_floating_rounded_window("settings"));
        assert!(!is_floating_rounded_window("add-provider"));
    }

    #[test]
    fn standard_window_background_matches_the_css_canvas() {
        assert_eq!(standard_window_background(true), Color(23, 22, 21, 255));
        assert_eq!(standard_window_background(false), Color(253, 252, 250, 255));
    }

    #[test]
    fn maximized_bounds_respect_work_area_and_auto_hide_taskbar() {
        assert_eq!(
            maximized_minmax_bounds((0, 0, 1920, 1040), (0, 0, 1920, 1080)),
            ((0, 0), (1920, 1040))
        );
        // Secondary monitor with negative X origin and top taskbar.
        assert_eq!(
            maximized_minmax_bounds((-1920, 40, 0, 1080), (-1920, 0, 0, 1080)),
            ((0, 40), (1920, 1040))
        );
        // Auto-hide taskbar leaves a 1px edge so the taskbar remains triggerable.
        assert_eq!(
            maximized_minmax_bounds((0, 0, 1920, 1080), (0, 0, 1920, 1080)),
            ((0, 0), (1920, 1079))
        );
    }

    #[test]
    fn maximized_client_rect_clamps_resize_frame_overhang() {
        assert_eq!(
            clamp_maximized_client_rect((-8, -8, 1928, 1048), (0, 0, 1920, 1040)),
            (0, 0, 1920, 1040)
        );
    }

    #[test]
    fn custom_frame_style_restores_caption_and_clip_children_without_popup() {
        let undecorated = STYLE_WS_POPUP | 0x0004_0000 | 0x0001_0000 | 0x0002_0000;
        let styled = custom_frame_window_style(undecorated);
        assert_eq!(styled & STYLE_WS_POPUP, 0);
        assert_ne!(styled & STYLE_WS_CAPTION, 0);
        assert_ne!(styled & STYLE_WS_SYSMENU, 0);
        assert_ne!(styled & STYLE_WS_CLIPCHILDREN, 0);
        // Existing resizable/maximize/minimize bits are preserved.
        assert_eq!(styled & (0x0004_0000 | 0x0001_0000 | 0x0002_0000), 0x0007_0000);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn style_bit_constants_match_win32_definitions() {
        use windows::Win32::UI::WindowsAndMessaging::{
            WS_CAPTION, WS_CLIPCHILDREN, WS_POPUP, WS_SYSMENU,
        };
        assert_eq!(STYLE_WS_POPUP, WS_POPUP.0);
        assert_eq!(STYLE_WS_CAPTION, WS_CAPTION.0);
        assert_eq!(STYLE_WS_SYSMENU, WS_SYSMENU.0);
        assert_eq!(STYLE_WS_CLIPCHILDREN, WS_CLIPCHILDREN.0);
    }
}
