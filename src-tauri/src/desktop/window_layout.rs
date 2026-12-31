//! Keep resizable desktop windows inside the current monitor's usable work area
//! and manage content-aware bounds for the floating translation window.
use serde::Serialize;
use tauri::{LogicalSize, PhysicalPosition, PhysicalSize, Position, Size, WebviewWindow};

use crate::{
    config::UserPreferences,
    selection::float_window::{translation_window_position, FloatPlacement},
};

pub(crate) const TRANSLATION_WINDOW_WIDTH: f64 = 460.0;
pub(crate) const TRANSLATION_WINDOW_MIN_WIDTH: f64 = 360.0;
pub(crate) const TRANSLATION_WINDOW_MIN_HEIGHT: f64 = 220.0;
pub(crate) const QUICK_TRANSLATE_MIN_HEIGHT: f64 = 380.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HeightFitResult {
    pub(crate) resized: bool,
    pub(crate) reached_bottom: bool,
    pub(crate) target_outer_height: u32,
}

/// Computes the new outer height for a top-anchored floating window so it can
/// extend downward while streaming and stop cleanly at the monitor's usable
/// bottom edge (allowing the inner scroll container to take over).
pub(crate) fn compute_downward_fit_height(
    current_outer_height: u32,
    window_top_y: i32,
    desired_outer_height: u32,
    min_outer_height: u32,
    work_y: i32,
    work_height: u32,
    allow_shrink: bool,
) -> HeightFitResult {
    let work_bottom = i64::from(work_y) + i64::from(work_height);
    let available_downward = (work_bottom - i64::from(window_top_y))
        .clamp(1, i64::from(work_height.max(1))) as u32;
    let clamped_min = min_outer_height.max(1).min(available_downward);
    let target_outer_height = desired_outer_height.clamp(clamped_min, available_downward);
    let reached_bottom = desired_outer_height >= available_downward;

    if !allow_shrink && target_outer_height <= current_outer_height {
        return HeightFitResult {
            resized: false,
            reached_bottom: reached_bottom && current_outer_height >= available_downward,
            target_outer_height: current_outer_height,
        };
    }

    if target_outer_height.abs_diff(current_outer_height) <= 1 {
        return HeightFitResult {
            resized: false,
            reached_bottom,
            target_outer_height: current_outer_height,
        };
    }

    HeightFitResult {
        resized: true,
        reached_bottom,
        target_outer_height,
    }
}

/// Estimates a compact, content-aware initial logical height for the floating
/// translation window before it appears so short translations open tight next
/// to the float button while longer texts claim sensible vertical headroom.
pub(crate) fn estimate_initial_translation_window_height(
    source: &str,
    provider_count: usize,
    source_font_size: u8,
    translation_font_size: u8,
    window_logical_width: f64,
    min_logical_height: f64,
    work_logical_height: f64,
) -> f64 {
    let src_font = f64::from(source_font_size.clamp(12, 20));
    let trans_font = f64::from(translation_font_size.clamp(12, 20));
    // Matches the 25px left + 25px right shared reading axis in MainWindow.tsx.
    let text_width = (window_logical_width - 50.0).max(200.0);
    let source_ems_per_line = (text_width / src_font).max(8.0);

    let mut total_source_lines = 0.0_f64;
    let mut paragraph_count = 0_usize;
    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        paragraph_count += 1;
        let ems: f64 = trimmed
            .chars()
            .map(|ch| {
                if ch.is_ascii() {
                    if ch.is_ascii_whitespace() {
                        0.32
                    } else {
                        0.55
                    }
                } else {
                    1.0
                }
            })
            .sum();
        total_source_lines += (ems / source_ems_per_line).ceil().max(1.0);
    }
    if paragraph_count == 0 {
        total_source_lines = 1.0;
    }

    let clamped_source_lines = total_source_lines.min(3.0);
    let source_overflows = total_source_lines > 3.0;
    let paragraph_gaps = paragraph_count.saturating_sub(1).min(2) as f64 * (src_font * 0.45);
    let source_height = 12.0
        + clamped_source_lines * (src_font * 1.55)
        + paragraph_gaps
        + if source_overflows { 8.0 + 18.0 } else { 12.0 + 1.0 };

    // Estimate a conservative, compact initial body height per provider card so
    // the window never opens overly tall and smoothly extends downward as tokens
    // stream in without abrupt shrinking.
    let expected_translation_lines = if total_source_lines <= 1.0 {
        1.2
    } else if total_source_lines <= 3.0 {
        (total_source_lines * 0.9).clamp(1.5, 3.0)
    } else {
        (total_source_lines * 0.8).clamp(3.0, 5.5)
    };
    let card_chrome = 42.0 + 12.0 + 2.0; // header + bottom padding + border
    let single_card_height = card_chrome + expected_translation_lines * (trans_font * 1.65);
    let providers = provider_count.max(1) as f64;
    let cards_height = providers * single_card_height + (providers - 1.0) * 10.0;

    let frame_and_titlebar = 22.0 + 40.0; // 10+10 shadow frame + 2 border + 40 titlebar
    let list_padding = 12.0 + 12.0; // pt-3 + pb-3
    let raw = frame_and_titlebar + source_height + list_padding + cards_height;

    let safe_work_h = work_logical_height.max(1.0);
    let effective_min = min_logical_height.min(safe_work_h).max(1.0);
    let initial_cap = if provider_count > 1 { 460.0 } else { 400.0 };
    let max_initial = (safe_work_h * 0.65).min(initial_cap).max(effective_min).min(safe_work_h);
    raw.clamp(effective_min, max_initial).round()
}

fn fit_axis(position: i32, size: u32, origin: i32, available: u32) -> (i32, u32) {
    let margin = 8_u32.min(available.saturating_sub(1) / 2);
    let size = size.max(1).min(available.saturating_sub(margin * 2).max(1));
    let start = i64::from(origin) + i64::from(margin);
    let end = (i64::from(origin) + i64::from(available) - i64::from(margin)
        - i64::from(size)).max(start);
    (i64::from(position).clamp(start, end) as i32, size)
}

fn clamp_min_axis(min_logical: f64, work_physical: u32, frame_physical: u32, scale: f64) -> f64 {
    let margin = 8_u32.min(work_physical.saturating_sub(1) / 2);
    let usable_inner = work_physical
        .saturating_sub(margin * 2)
        .saturating_sub(frame_physical)
        .max(1);
    let max_logical = (f64::from(usable_inner) / scale.max(0.1)).floor().max(1.0);
    min_logical.min(max_logical).max(1.0)
}

pub(crate) fn fit_resizable_window(
    window: &WebviewWindow,
    default_width: f64,
    default_height: f64,
    min_width: f64,
    min_height: f64,
    preserve_current_size: bool,
) -> Result<(), String> {
    let monitor = window.current_monitor().map_err(|e| e.to_string())?
        .or(window.primary_monitor().map_err(|e| e.to_string())?)
        .ok_or_else(|| "No monitor is available for the window.".to_string())?;
    let work = monitor.work_area();
    let scale = monitor.scale_factor();
    let position = window.outer_position().map_err(|e| e.to_string())?;
    let outer = window.outer_size().map_err(|e| e.to_string())?;
    let inner = window.inner_size().map_err(|e| e.to_string())?;
    let frame_width = outer.width.saturating_sub(inner.width);
    let frame_height = outer.height.saturating_sub(inner.height);

    let effective_min_w = clamp_min_axis(min_width, work.size.width, frame_width, scale);
    let effective_min_h = clamp_min_axis(min_height, work.size.height, frame_height, scale);

    let target_outer_w = if preserve_current_size && inner.width > 0 {
        inner.width.max((effective_min_w * scale).round() as u32) + frame_width
    } else {
        (default_width * scale).round() as u32 + frame_width
    };
    let target_outer_h = if preserve_current_size && inner.height > 0 {
        inner.height.max((effective_min_h * scale).round() as u32) + frame_height
    } else {
        (default_height * scale).round() as u32 + frame_height
    };

    let (x, width) = fit_axis(position.x, target_outer_w, work.position.x, work.size.width);
    let (y, height) = fit_axis(position.y, target_outer_h, work.position.y, work.size.height);

    window
        .set_min_size(Some(LogicalSize::new(effective_min_w, effective_min_h)))
        .map_err(|e| e.to_string())?;
    window
        .set_size(PhysicalSize::new(
            width.saturating_sub(frame_width).max(1),
            height.saturating_sub(frame_height).max(1),
        ))
        .map_err(|e| e.to_string())?;
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|e| e.to_string())
}

pub(crate) fn resolve_translation_window_logical_width(
    window: &WebviewWindow,
    placement: FloatPlacement,
) -> f64 {
    let work_logical_width = (f64::from(placement.work_width) / placement.scale_factor.max(0.1))
        .floor()
        .max(1.0);
    let current_logical_width = window
        .inner_size()
        .ok()
        .filter(|size| size.width > 0)
        .and_then(|size| {
            let scale = window.scale_factor().ok().filter(|s| *s > 0.1)?;
            Some(f64::from(size.width) / scale)
        })
        .unwrap_or(TRANSLATION_WINDOW_WIDTH);
    let effective_min = TRANSLATION_WINDOW_MIN_WIDTH.min(work_logical_width).max(1.0);
    current_logical_width.clamp(effective_min, work_logical_width)
}

pub(crate) fn apply_translation_window_bounds(
    window: &WebviewWindow,
    placement: FloatPlacement,
    logical_width: f64,
    logical_height: f64,
) -> Result<(), String> {
    let scale = placement.scale_factor.max(0.1);
    let (frame_width, frame_height) = match (window.outer_size(), window.inner_size()) {
        (Ok(outer), Ok(inner)) if outer.width > 0 && outer.height > 0 => (
            outer.width.saturating_sub(inner.width),
            outer.height.saturating_sub(inner.height),
        ),
        _ => (0, 0),
    };
    let target_outer_width = ((logical_width * scale).round().max(1.0) as u32 + frame_width)
        .min(placement.work_width.max(1));
    let target_outer_height = ((logical_height * scale).round().max(1.0) as u32 + frame_height)
        .min(placement.work_height.max(1));
    let target_inner_width = target_outer_width.saturating_sub(frame_width).max(1);
    let target_inner_height = target_outer_height.saturating_sub(frame_height).max(1);
    let position = translation_window_position(placement, target_outer_width, target_outer_height);
    window
        .set_size(Size::Physical(PhysicalSize::new(
            target_inner_width,
            target_inner_height,
        )))
        .map_err(|error| error.to_string())?;
    window
        .set_position(Position::Physical(PhysicalPosition::new(position.x, position.y)))
        .map_err(|error| error.to_string())
}

pub(crate) fn compute_initial_translation_window_bounds(
    window: &WebviewWindow,
    placement: FloatPlacement,
    source: &str,
    provider_count: usize,
    preferences: &UserPreferences,
) -> (f64, f64) {
    let scale = placement.scale_factor.max(0.1);
    let work_logical_height = (f64::from(placement.work_height) / scale).floor().max(1.0);
    let logical_width = resolve_translation_window_logical_width(window, placement);
    let logical_height = estimate_initial_translation_window_height(
        source,
        provider_count,
        preferences.source_font_size,
        preferences.translation_font_size,
        logical_width,
        TRANSLATION_WINDOW_MIN_HEIGHT,
        work_logical_height,
    );
    (logical_width, logical_height)
}

/// Computes a compact fallback translation window position from the float
/// placement (used when showing a float-triggered error state).
pub(crate) fn position_translation_window(
    window: &WebviewWindow,
    placement: FloatPlacement,
) -> Result<(), String> {
    let logical_width = resolve_translation_window_logical_width(window, placement);
    apply_translation_window_bounds(
        window,
        placement,
        logical_width,
        TRANSLATION_WINDOW_MIN_HEIGHT.max(240.0),
    )
}

pub(crate) fn ensure_quick_translate_window_height(window: &WebviewWindow) {
    let Ok(inner) = window.inner_size() else {
        return;
    };
    let Ok(scale) = window.scale_factor() else {
        return;
    };
    if scale <= 0.1 || f64::from(inner.height) / scale >= QUICK_TRANSLATE_MIN_HEIGHT - 1.0 {
        return;
    }
    let current_width = (f64::from(inner.width) / scale).max(TRANSLATION_WINDOW_MIN_WIDTH);
    let _ = fit_resizable_window(
        window,
        current_width,
        QUICK_TRANSLATE_MIN_HEIGHT,
        TRANSLATION_WINDOW_MIN_WIDTH,
        TRANSLATION_WINDOW_MIN_HEIGHT,
        false,
    );
}

pub(crate) fn fit_translation_window_height_for_window(
    window: &WebviewWindow,
    desired_logical_height: f64,
    allow_shrink: bool,
) -> Result<HeightFitResult, String> {
    if !desired_logical_height.is_finite() || desired_logical_height <= 0.0 {
        return Ok(HeightFitResult {
            resized: false,
            reached_bottom: false,
            target_outer_height: 0,
        });
    }
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false) {
        return Ok(HeightFitResult {
            resized: false,
            reached_bottom: false,
            target_outer_height: 0,
        });
    }
    let monitor = window
        .current_monitor()
        .map_err(|error| error.to_string())?
        .or(window.primary_monitor().map_err(|error| error.to_string())?)
        .ok_or_else(|| "No monitor is available for the translation window.".to_string())?;
    let work = monitor.work_area();
    let scale = monitor.scale_factor().max(0.1);
    let position = window.outer_position().map_err(|error| error.to_string())?;
    let outer = window.outer_size().map_err(|error| error.to_string())?;
    let inner = window.inner_size().map_err(|error| error.to_string())?;
    let frame_height = outer.height.saturating_sub(inner.height);
    let desired_outer_height = (desired_logical_height * scale).round().max(1.0) as u32 + frame_height;
    let min_outer_height =
        (TRANSLATION_WINDOW_MIN_HEIGHT * scale).round().max(1.0) as u32 + frame_height;

    let result = compute_downward_fit_height(
        outer.height,
        position.y,
        desired_outer_height,
        min_outer_height,
        work.position.y,
        work.size.height,
        allow_shrink,
    );
    if result.resized {
        let target_inner_height = result.target_outer_height.saturating_sub(frame_height).max(1);
        window
            .set_size(Size::Physical(PhysicalSize::new(
                inner.width.max(1),
                target_inner_height,
            )))
            .map_err(|error| error.to_string())?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::{
        clamp_min_axis, compute_downward_fit_height, estimate_initial_translation_window_height,
        fit_axis, HeightFitResult,
    };

    #[test]
    fn fits_scaled_window_and_keeps_taskbar_area_clear() {
        assert_eq!(fit_axis(0, 1140, 0, 1040), (8, 1024));
        assert_eq!(fit_axis(1500, 960, 0, 1920), (952, 960));
    }

    #[test]
    fn handles_negative_monitor_origins_and_tiny_work_areas() {
        assert_eq!(fit_axis(0, 640, -1920, 1920), (-648, 640));
        assert_eq!(fit_axis(-3000, 640, -1920, 1920), (-1912, 640));
        assert_eq!(fit_axis(0, 640, 0, 1), (0, 1));
        assert_eq!(fit_axis(200, 100, 0, 0), (0, 1));
    }

    #[test]
    fn clamps_minimum_window_size_to_small_work_areas() {
        assert_eq!(clamp_min_axis(760.0, 1920, 0, 1.0), 760.0);
        assert_eq!(clamp_min_axis(760.0, 600, 0, 1.0), 584.0);
        assert_eq!(clamp_min_axis(760.0, 1200, 0, 2.0), 592.0);
    }

    #[test]
    fn extends_downward_while_streaming_and_stops_at_work_area_bottom() {
        // Window top at y=200 on 1040px work area -> 840px available downward.
        assert_eq!(
            compute_downward_fit_height(300, 200, 520, 220, 0, 1040, false),
            HeightFitResult {
                resized: true,
                reached_bottom: false,
                target_outer_height: 520,
            }
        );

        // Streaming grows past bottom (desired 980 > 840 available) -> caps at 840 and reports reached_bottom.
        assert_eq!(
            compute_downward_fit_height(520, 200, 980, 220, 0, 1040, false),
            HeightFitResult {
                resized: true,
                reached_bottom: true,
                target_outer_height: 840,
            }
        );

        // Further growth once pinned to bottom is a no-op so scrolling takes over smoothly.
        assert_eq!(
            compute_downward_fit_height(840, 200, 1120, 220, 0, 1040, false),
            HeightFitResult {
                resized: false,
                reached_bottom: true,
                target_outer_height: 840,
            }
        );
    }

    #[test]
    fn downward_fit_never_shrinks_during_streaming_but_shrinks_when_allowed() {
        assert_eq!(
            compute_downward_fit_height(460, 200, 320, 220, 0, 1040, false),
            HeightFitResult {
                resized: false,
                reached_bottom: false,
                target_outer_height: 460,
            }
        );
        assert_eq!(
            compute_downward_fit_height(460, 200, 320, 220, 0, 1040, true),
            HeightFitResult {
                resized: true,
                reached_bottom: false,
                target_outer_height: 320,
            }
        );
        // Never shrinks below min_outer_height.
        assert_eq!(
            compute_downward_fit_height(320, 200, 140, 220, 0, 1040, true),
            HeightFitResult {
                resized: true,
                reached_bottom: false,
                target_outer_height: 220,
            }
        );
    }

    #[test]
    fn initial_height_scales_with_source_length_and_provider_count() {
        let short_single = estimate_initial_translation_window_height(
            "Hello world",
            1,
            14,
            16,
            460.0,
            220.0,
            1040.0,
        );
        let long_single = estimate_initial_translation_window_height(
            &"这是一段较长的中文段落，用来验证悬浮翻译窗口能够根据内容多少智能调整初始出现高度。".repeat(6),
            1,
            14,
            16,
            460.0,
            220.0,
            1040.0,
        );
        let short_multi = estimate_initial_translation_window_height(
            "Hello world",
            2,
            14,
            16,
            460.0,
            220.0,
            1040.0,
        );

        assert!((220.0..=260.0).contains(&short_single), "short_single={short_single}");
        assert!(long_single > short_single + 140.0, "long_single={long_single} short_single={short_single}");
        assert!(short_multi > short_single + 70.0, "short_multi={short_multi} short_single={short_single}");
        assert!(long_single <= 400.0);
    }
}
