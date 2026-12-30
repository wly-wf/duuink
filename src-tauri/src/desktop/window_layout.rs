//! Keep resizable desktop windows inside the current monitor's usable work area.
use tauri::{LogicalSize, PhysicalPosition, PhysicalSize, WebviewWindow};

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

#[cfg(test)]
mod tests {
    use super::{clamp_min_axis, fit_axis};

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
}
