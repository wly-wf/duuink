use serde::Serialize;
use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use super::state::Anchor;

pub(crate) const FLOAT_BUTTON_SIZE: i32 = 20;
pub(crate) const FLOAT_SIZE: i32 = FLOAT_BUTTON_SIZE + 6;
pub(crate) const FLOAT_PADDING: i32 = (FLOAT_SIZE - FLOAT_BUTTON_SIZE) / 2;
pub(crate) const FLOAT_ANCHOR_GAP: i32 = 10;
pub(crate) const FLOAT_ANCHOR_VERTICAL_GAP: i32 = 28;
pub(crate) const FLOAT_CORNER_RADIUS: i32 = 6;
const FLOAT_REGION_CORNER_DIAMETER: i32 = (FLOAT_CORNER_RADIUS + FLOAT_PADDING) * 2;
const FLOAT_HIDE_FALLBACK_MS: u64 = 190;
const TRANSLATION_WINDOW_GAP: i32 = 12;

static FLOAT_VISIBILITY_SEQ: AtomicU64 = AtomicU64::new(0);
static FLOAT_LOGICAL_VISIBLE: AtomicBool = AtomicBool::new(false);
static FLOAT_LAST_SCALE_MILLIS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug)]
pub(crate) struct FloatPlacement {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) scale_factor: f64,
    pub(crate) work_x: i32,
    pub(crate) work_y: i32,
    pub(crate) work_width: u32,
    pub(crate) work_height: u32,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FloatVisibilitySnapshot {
    pub(crate) visible: bool,
    pub(crate) seq: u64,
}

pub(crate) fn is_float_logically_visible() -> bool {
    FLOAT_LOGICAL_VISIBLE.load(Ordering::SeqCst)
}

pub(crate) fn current_visibility_snapshot() -> FloatVisibilitySnapshot {
    let seq = FLOAT_VISIBILITY_SEQ.load(Ordering::SeqCst);
    let visible = FLOAT_LOGICAL_VISIBLE.load(Ordering::SeqCst);
    FloatVisibilitySnapshot { visible, seq }
}

pub(crate) fn physical_float_metric(logical_pixels: i32, scale_factor: f64) -> i32 {
    (f64::from(logical_pixels) * scale_factor).round().max(1.0) as i32
}

pub(crate) fn clamp_float_position_for_scale(
    anchor: Anchor,
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
    scale_factor: f64,
) -> Anchor {
    // Clamp the right and bottom bounds against the physical window size so
    // HiDPI monitors (125%–200%) never clip the float button off-screen, while
    // keeping the anchor offsets consistent with the user-tuned placement.
    let physical_size = physical_float_metric(FLOAT_SIZE, scale_factor);
    let max_x = (work_x + work_width as i32 - physical_size).max(work_x);
    let max_y = (work_y + work_height as i32 - physical_size).max(work_y);
    Anchor {
        x: anchor
            .x
            .saturating_add(FLOAT_ANCHOR_GAP)
            .saturating_sub(FLOAT_PADDING)
            .clamp(work_x, max_x),
        y: anchor
            .y
            .saturating_sub(FLOAT_ANCHOR_VERTICAL_GAP)
            .saturating_sub(FLOAT_SIZE)
            .saturating_add(FLOAT_PADDING)
            .clamp(work_y, max_y),
    }
}

#[cfg(test)]
pub(crate) fn clamp_float_position(
    anchor: Anchor,
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
) -> Anchor {
    clamp_float_position_for_scale(anchor, work_x, work_y, work_width, work_height, 1.0)
}

pub(crate) fn translation_window_position(
    placement: FloatPlacement,
    window_width: u32,
    window_height: u32,
) -> Anchor {
    let work_left = placement.work_x;
    let work_right = placement.work_x + placement.work_width as i32;
    let work_top = placement.work_y;
    let work_bottom = placement.work_y + placement.work_height as i32;
    let max_x = (work_right - window_width as i32).max(work_left);
    let max_y = (work_bottom - window_height as i32).max(work_top);
    let gap = physical_float_metric(TRANSLATION_WINDOW_GAP, placement.scale_factor);
    let right_x = placement
        .x
        .saturating_add(placement.width as i32)
        .saturating_add(gap);
    let left_x = placement
        .x
        .saturating_sub(window_width as i32)
        .saturating_sub(gap);

    let right_fits = right_x.saturating_add(window_width as i32) <= work_right;
    let left_fits = left_x >= work_left;
    let space_right = work_right.saturating_sub(placement.x.saturating_add(placement.width as i32));
    let space_left = placement.x.saturating_sub(work_left);

    let x = if right_fits {
        right_x
    } else if left_fits {
        left_x
    } else if space_right >= space_left {
        right_x
    } else {
        left_x
    };
    Anchor {
        x: x.clamp(work_left, max_x),
        y: placement.y.clamp(work_top, max_y),
    }
}

fn set_float_cloaked(hwnd: windows::Win32::Foundation::HWND, cloaked: bool) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    let value: i32 = i32::from(cloaked);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            std::ptr::from_ref(&value).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

fn cloak_and_hide_hwnd(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::{
        Graphics::Dwm::DwmFlush,
        UI::WindowsAndMessaging::{ShowWindow, SW_HIDE},
    };
    // Cloak in DWM and wait one VSync before SW_HIDE so Chromium's WebView2
    // surface teardown on SW_HIDE (WebView2Feedback #5607) happens while the
    // HWND is already excluded from DWM composition, preventing any white box.
    set_float_cloaked(hwnd, true);
    unsafe {
        let _ = DwmFlush();
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

const FLOAT_SUBCLASS_ID: usize = 0x464C_4F54;

fn float_window_style(current: u32) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{
        WS_CAPTION, WS_CLIPCHILDREN, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
        WS_THICKFRAME,
    };
    let strip = (WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0;
    let add = (WS_POPUP | WS_CLIPCHILDREN).0;
    (current & !strip) | add
}

fn float_window_ex_style(current: u32) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{
        WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };
    (current & !WS_EX_APPWINDOW.0) | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0
}

/// Suppresses default Win32 non-client and background painting on the
/// transparent selection-float HWND. Clicking the embedded WebView2 child can
/// still trigger `WM_NCACTIVATE` / `WM_NCPAINT` on the parent window even with
/// `WS_EX_NOACTIVATE`; letting `DefWindowProcW` handle those messages paints a
/// legacy opaque frame onto the parent GDI surface behind WebView2, producing a
/// brief white box around the button until `SW_HIDE`.
unsafe extern "system" fn float_window_subclass_proc(
    hwnd: windows::Win32::Foundation::HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
    subclass_id: usize,
    _reference_data: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::{
        Foundation::LRESULT,
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass},
            WindowsAndMessaging::{
                WM_ERASEBKGND, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCPAINT,
            },
        },
    };

    match message {
        WM_NCCALCSIZE => return LRESULT(0),
        WM_NCPAINT => return LRESULT(0),
        WM_NCACTIVATE => return LRESULT(1),
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCDESTROY => {
            let _ = unsafe {
                RemoveWindowSubclass(hwnd, Some(float_window_subclass_proc), subclass_id)
            };
        }
        _ => {}
    }

    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

pub(crate) fn shape_float_window_as_round_rect(
    hwnd: windows::Win32::Foundation::HWND,
    scale_factor: f64,
) -> Result<(), String> {
    use windows::Win32::{
        Foundation::RECT,
        Graphics::{
            Dwm::{
                DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
                DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
            },
            Gdi::{CreateRoundRectRgn, DeleteObject, HGDIOBJ, SetWindowRgn},
        },
        UI::{
            Shell::SetWindowSubclass,
            WindowsAndMessaging::{
                GetClientRect, GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_EXSTYLE,
                GWL_STYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
            },
        },
    };

    if !unsafe {
        SetWindowSubclass(
            hwnd,
            Some(float_window_subclass_proc),
            FLOAT_SUBCLASS_ID,
            0,
        )
    }
    .as_bool()
    {
        return Err("Could not install the selection-float window subclass.".into());
    }

    // Strip standard window frame bits and mark as a non-activating tool popup.
    let style = float_window_style(unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32);
    unsafe { SetWindowLongW(hwnd, GWL_STYLE, style as i32) };

    let ex_style = float_window_ex_style(unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32);
    unsafe { SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style as i32) };

    // Disable Windows DWM show/hide transitions, native corner rounding, and
    // border tint so DWM never leaves a lingering ghost shadow on hide or
    // double-animates on top of CSS motion on show. Avoid DWMNCRP_DISABLED,
    // which causes UxTheme to fall back to painting an opaque legacy frame on
    // non-client activation messages.
    let disable_transitions = 1i32;
    let corner_preference = DWMWCP_DONOTROUND;
    let border_color = DWMWA_COLOR_NONE;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            std::ptr::from_ref(&disable_transitions).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&corner_preference).cast(),
            std::mem::size_of_val(&corner_preference) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            std::ptr::from_ref(&border_color).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }

    unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            physical_float_metric(FLOAT_SIZE, scale_factor),
            physical_float_metric(FLOAT_SIZE, scale_factor),
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
        )
    }
    .map_err(|error| error.to_string())?;

    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) }.map_err(|error| error.to_string())?;

    let region = unsafe {
        CreateRoundRectRgn(
            client.left,
            client.top,
            client.right,
            client.bottom,
            physical_float_metric(FLOAT_REGION_CORNER_DIAMETER, scale_factor),
            physical_float_metric(FLOAT_REGION_CORNER_DIAMETER, scale_factor),
        )
    };
    if region.is_invalid() {
        return Err("Could not create the rounded selection-float region.".into());
    }

    if unsafe { SetWindowRgn(hwnd, Some(region), true) } == 0 {
        let _ = unsafe { DeleteObject(HGDIOBJ(region.0)) };
        return Err("Could not apply the rounded selection-float region.".into());
    }

    FLOAT_LAST_SCALE_MILLIS.store((scale_factor * 1000.0).round() as u64, Ordering::Relaxed);
    Ok(())
}

pub(crate) fn handle_scale_factor_changed(window: &tauri::Window, scale_factor: f64) {
    if let Ok(hwnd) = window.hwnd() {
        if let Err(error) = shape_float_window_as_round_rect(hwnd, scale_factor) {
            eprintln!("Could not reshape selection float after DPI change: {error}");
        }
    }
}

pub(crate) fn monitor_for_anchor(
    window: &WebviewWindow,
    anchor: &Anchor,
) -> Result<tauri::Monitor, String> {
    let monitors = window.available_monitors().map_err(|error| error.to_string())?;
    if let Some(monitor) = monitors.iter().find(|monitor| {
        let position = monitor.position();
        let size = monitor.size();
        anchor.x >= position.x
            && anchor.x < position.x + size.width as i32
            && anchor.y >= position.y
            && anchor.y < position.y + size.height as i32
    }) {
        return Ok(monitor.clone());
    }

    window
        .current_monitor()
        .map_err(|error| error.to_string())?
        .or_else(|| monitors.into_iter().next())
        .ok_or_else(|| "No monitor is available for the selection float.".to_string())
}

pub(crate) fn show_float(app: &AppHandle, anchor: Anchor, generation: u64) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };

    let window = app
        .get_webview_window("selection-float")
        .ok_or_else(|| "Selection float window is unavailable.".to_string())?;
    let monitor = monitor_for_anchor(&window, &anchor)?;
    let work_area = monitor.work_area();
    let target_scale = monitor.scale_factor();
    let position = clamp_float_position_for_scale(
        anchor,
        work_area.position.x,
        work_area.position.y,
        work_area.size.width,
        work_area.size.height,
        target_scale,
    );

    let seq = FLOAT_VISIBILITY_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    FLOAT_LOGICAL_VISIBLE.store(true, Ordering::SeqCst);

    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    let target_scale_millis = (target_scale * 1000.0).round() as u64;
    if FLOAT_LAST_SCALE_MILLIS.load(Ordering::Relaxed) != target_scale_millis {
        shape_float_window_as_round_rect(hwnd, target_scale)?;
    }

    // Keep cloaked while positioning and revealing the HWND, flush one VSync so
    // WebView2's transparent surface is mapped, then atomically uncloak in DWM.
    set_float_cloaked(hwnd, true);
    unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            position.x,
            position.y,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
        )
    }
    .map_err(|error| error.to_string())?;
    unsafe {
        let _ = windows::Win32::Graphics::Dwm::DwmFlush();
    }
    set_float_cloaked(hwnd, false);
    window
        .emit(
            "selection-float:show",
            serde_json::json!({ "generation": generation, "seq": seq }),
        )
        .map_err(|error| error.to_string())
}

pub(crate) fn finish_hide_float_native(app: &AppHandle, seq: u64) {
    if FLOAT_VISIBILITY_SEQ.load(Ordering::SeqCst) != seq {
        return;
    }
    let callback_app = app.clone();
    let _ = app.run_on_main_thread(move || {
        if FLOAT_VISIBILITY_SEQ.load(Ordering::SeqCst) != seq {
            return;
        }
        let Some(window) = callback_app.get_webview_window("selection-float") else {
            return;
        };
        if let Ok(hwnd) = window.hwnd() {
            cloak_and_hide_hwnd(hwnd);
        }
    });
}

pub(crate) fn hide_float(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("selection-float")
        .ok_or_else(|| "Selection float window is unavailable.".to_string())?;
    if !FLOAT_LOGICAL_VISIBLE.swap(false, Ordering::SeqCst) {
        return Ok(());
    }
    let seq = FLOAT_VISIBILITY_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    window
        .emit(
            "selection-float:hide",
            serde_json::json!({ "seq": seq, "immediate": false }),
        )
        .map_err(|error| error.to_string())?;

    // Guarantee native hide even if the WebView is throttled and misses its
    // transition-end acknowledgement.
    let fallback_app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(FLOAT_HIDE_FALLBACK_MS)).await;
        finish_hide_float_native(&fallback_app, seq);
    });
    Ok(())
}

pub(crate) async fn hide_float_immediately(app: &AppHandle) -> Result<(), String> {
    let Some(window) = app.get_webview_window("selection-float") else {
        return Ok(());
    };
    FLOAT_LOGICAL_VISIBLE.store(false, Ordering::SeqCst);
    let seq = FLOAT_VISIBILITY_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let capture_window = window.clone();
    // Hide the native HWND and flush DWM *before* resetting the DOM opacity so
    // the user never sees an empty backing frame during click-to-translate.
    window
        .run_on_main_thread(move || {
            let result = capture_window
                .hwnd()
                .map_err(|error| error.to_string())
                .map(|hwnd| {
                    cloak_and_hide_hwnd(hwnd);
                });
            let _ = sender.send(result);
        })
        .map_err(|error| error.to_string())?;
    receiver.await.map_err(|error| error.to_string())??;
    let _ = window.emit(
        "selection-float:hide",
        serde_json::json!({ "seq": seq, "immediate": true }),
    );
    Ok(())
}

pub(crate) fn capture_float_placement(app: &AppHandle) -> Result<FloatPlacement, String> {
    let window = app
        .get_webview_window("selection-float")
        .ok_or_else(|| "Selection float window is unavailable.".to_string())?;
    let position = window.outer_position().map_err(|error| error.to_string())?;
    let size = window.outer_size().map_err(|error| error.to_string())?;
    let monitor = monitor_for_anchor(
        &window,
        &Anchor {
            x: position.x,
            y: position.y,
        },
    )?;
    let scale_factor = monitor.scale_factor();
    let work_area = monitor.work_area();

    Ok(FloatPlacement {
        x: position.x,
        y: position.y,
        width: size.width,
        scale_factor,
        work_x: work_area.position.x,
        work_y: work_area.position.y,
        work_width: work_area.size.width,
        work_height: work_area.size.height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_float_position_for_hidpi_keeps_physical_window_inside_right_edge() {
        // At 200% DPI, FLOAT_SIZE (26) becomes 52 physical pixels.
        let clamped = clamp_float_position_for_scale(
            Anchor { x: 1900, y: 120 },
            0,
            0,
            1920,
            1080,
            2.0,
        );
        assert_eq!(clamped.x, 1920 - 52);
        assert_eq!(clamped.y, 120 - FLOAT_ANCHOR_VERTICAL_GAP - FLOAT_SIZE + FLOAT_PADDING);
    }

    #[test]
    fn clamp_float_position_for_hidpi_keeps_physical_window_inside_bottom_edge() {
        let clamped = clamp_float_position_for_scale(
            Anchor { x: 300, y: 1120 },
            0,
            0,
            1920,
            1080,
            1.5,
        );
        let physical_size = physical_float_metric(FLOAT_SIZE, 1.5);
        assert_eq!(physical_size, 39);
        assert_eq!(clamped.y, 1080 - physical_size);
    }

    #[test]
    fn translation_window_flips_left_at_right_edge_and_right_at_left_edge() {
        // Float button pinned at right edge of a 1920px screen -> window opens cleanly to the left.
        let right_edge = FloatPlacement {
            x: 1894,
            y: 260,
            width: 26,
            scale_factor: 1.0,
            work_x: 0,
            work_y: 0,
            work_width: 1920,
            work_height: 1040,
        };
        assert_eq!(
            translation_window_position(right_edge, 460, 260),
            Anchor { x: 1894 - 460 - 12, y: 260 }
        );

        // Float button at left edge of a 1920px screen -> window opens cleanly to the right.
        let left_edge = FloatPlacement {
            x: 4,
            y: 260,
            width: 26,
            scale_factor: 1.0,
            work_x: 0,
            work_y: 0,
            work_width: 1920,
            work_height: 1040,
        };
        assert_eq!(
            translation_window_position(left_edge, 460, 260),
            Anchor { x: 4 + 26 + 12, y: 260 }
        );
    }

    #[test]
    fn translation_window_respects_hidpi_gap_and_negative_monitor_origin() {
        // Secondary monitor on the left (-1920..0) at 150% DPI, float near its right edge.
        let placement = FloatPlacement {
            x: -39,
            y: 900,
            width: 39,
            scale_factor: 1.5,
            work_x: -1920,
            work_y: 0,
            work_width: 1920,
            work_height: 1040,
        };
        let gap = physical_float_metric(TRANSLATION_WINDOW_GAP, 1.5);
        assert_eq!(gap, 18);
        let pos = translation_window_position(placement, 690, 360);
        assert_eq!(pos.x, -39 - 690 - 18);
        // Clamped upward so bottom touches 1040 cleanly.
        assert_eq!(pos.y, 1040 - 360);
    }

    #[test]
    fn float_window_styles_use_frameless_popup_and_non_activating_tool_bits() {
        use windows::Win32::UI::WindowsAndMessaging::{
            WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
            WS_THICKFRAME,
        };

        let initial_style =
            (WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_CLIPSIBLINGS).0;
        let styled = float_window_style(initial_style);
        assert_ne!(styled & WS_POPUP.0, 0);
        assert_ne!(styled & WS_CLIPCHILDREN.0, 0);
        assert_ne!(styled & WS_CLIPSIBLINGS.0, 0);
        assert_eq!(
            styled & (WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0,
            0
        );

        let initial_ex = (WS_EX_APPWINDOW | WS_EX_TOPMOST).0;
        let ex_styled = float_window_ex_style(initial_ex);
        assert_eq!(ex_styled & WS_EX_APPWINDOW.0, 0);
        assert_ne!(ex_styled & WS_EX_TOOLWINDOW.0, 0);
        assert_ne!(ex_styled & WS_EX_NOACTIVATE.0, 0);
        assert_ne!(ex_styled & WS_EX_TOPMOST.0, 0);
    }
}
