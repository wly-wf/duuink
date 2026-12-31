mod config;
mod custom_providers;
mod desktop;
mod logging;
pub mod ocr;
pub mod selection;
mod translation;

pub use config::cleanup_credentials_if_requested;
use config::*;
use custom_providers::{
    custom_provider_ids, is_custom_provider, new_custom_provider_id, save_custom_provider_ids,
};
use desktop::{
    autostart,
    native_frame::{
        configure_standard_window_frame, standard_window_background,
        update_standard_window_appearance, window_uses_dark_theme,
    },
    shortcuts, single_instance,
    tray::{
        initialize_tray_icon, refresh_tray_auto_selection, sync_tray_icon_theme,
    },
    window_layout::{
        compute_downward_fit_height, estimate_initial_translation_window_height,
        fit_resizable_window, HeightFitResult,
    },
};
#[cfg(test)]
use desktop::tray::{is_tray_primary_activation, tray_icon_image_for_taskbar};
use ocr::{enhanced as enhanced_ocr, screenshot, wechat as wechat_ocr};
use selection::{
    float_window::{
        capture_float_placement, current_visibility_snapshot, finish_hide_float_native,
        handle_scale_factor_changed as handle_float_scale_factor_changed, hide_float,
        hide_float_immediately, shape_float_window_as_round_rect, show_float,
        translation_window_position, FloatPlacement, FloatVisibilitySnapshot, FLOAT_SIZE,
    },
    mouse_hook,
    state::{self as selection_state, SelectionController, StateChange},
    windows::{self as windows_selection, capture_selection, CaptureOutcome},
};
#[cfg(test)]
use selection::{
    float_window::{clamp_float_position, physical_float_metric},
    state::Anchor,
};
#[cfg(test)]
use translation::direction::TranslationDirection;
#[cfg(test)]
use translation::network::build_http_client;
use translation::{
    api::*,
    direction::TargetLanguage,
    network::shared_http_client,
    runtime as translation_runtime,
};
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicU64, AtomicU8, Ordering},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{
    window::Color,
    webview::PageLoadEvent,
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Position, Size, Theme, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};
#[cfg(test)]
use tauri::tray::{MouseButton, MouseButtonState};

pub(crate) const CREATE_NO_WINDOW: u32 = 0x08000000;
const THINKING_DISABLED: &str = "disabled";
const TRANSLATION_WINDOW_WIDTH: f64 = 460.0;
const TRANSLATION_WINDOW_MIN_WIDTH: f64 = 360.0;
const TRANSLATION_WINDOW_MIN_HEIGHT: f64 = 220.0;
const QUICK_TRANSLATE_MIN_HEIGHT: f64 = 380.0;
const SETTINGS_WINDOW_WIDTH: f64 = 960.0;
const SETTINGS_WINDOW_HEIGHT: f64 = 680.0;
const SETTINGS_WINDOW_MIN_WIDTH: f64 = 640.0;
const SETTINGS_WINDOW_MIN_HEIGHT: f64 = 480.0;
const ADD_PROVIDER_WINDOW_WIDTH: f64 = 560.0;
const ADD_PROVIDER_WINDOW_HEIGHT: f64 = 560.0;
const ADD_PROVIDER_WINDOW_MIN_WIDTH: f64 = 460.0;
const ADD_PROVIDER_WINDOW_MIN_HEIGHT: f64 = 460.0;

static NEXT_TRANSLATION_REQUEST_ID: AtomicU64 = AtomicU64::new(0);
// 0 = unknown, 1 = normal, 2 = maximized. Kept lock-free so synchronous
// WindowEvent::Resized callbacks during window creation/reveal can never
// re-enter Mutex<SettingsWindowState>.
static SETTINGS_LAST_MAXIMIZED: AtomicU8 = AtomicU8::new(0);

pub(crate) fn wide_null(value: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.as_ref().encode_wide().chain(Some(0)).collect()
}

// MinGW links Muda's unused About-dialog object into the unit-test executable,
// but that executable does not receive Tauri's Common Controls v6 manifest.
// The production application is unaffected; tests never invoke this entry point.
#[cfg(test)]
#[no_mangle]
unsafe extern "system" fn TaskDialogIndirect(
    _config: *const std::ffi::c_void,
    _button: *mut i32,
    _radio_button: *mut i32,
    _verification_checked: *mut i32,
) -> i32 {
    0x8000_4001_u32 as i32
}

#[cfg(test)]
mod regression_tests;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TranslationBatch {
    source: String,
    target_language: TargetLanguage,
    request_id: u64,
    results: Vec<ProviderTranslation>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderTranslation {
    provider_id: String,
    model: String,
    target_language: TargetLanguage,
    revision: u64,
    translation: Option<String>,
    error: Option<String>,
    streaming: bool,
    stream_seq: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TranslationStreamUpdate {
    request_id: u64,
    provider_id: String,
    model: String,
    revision: u64,
    stream_seq: u64,
    translation: Option<String>,
}

impl TranslationBatch {
    fn begin_model_refresh(&mut self, provider: &str, model: &str, language: Option<TargetLanguage>) -> Result<u64, String> {
        let target = self.results.iter_mut().find(|result| result.provider_id == provider && result.model == model)
            .ok_or("未找到要重新翻译的模型。")?;
        if language.is_none() && (target.streaming || (target.translation.is_none() && target.error.is_none())) {
            return Err("该模型正在翻译，请稍候。".into());
        }
        target.revision += 1;
        if let Some(language) = language { target.target_language = language; }
        target.translation = None;
        target.error = None;
        target.streaming = true;
        target.stream_seq = 0;
        Ok(target.revision)
    }

    fn apply_model_stream(&mut self, provider: &str, model: &str, revision: u64, translation: Option<String>) -> Option<u64> {
        let target = self.results.iter_mut().find(|result| {
            result.provider_id == provider && result.model == model
                && result.revision == revision && result.streaming
        })?;
        target.stream_seq = target.stream_seq.saturating_add(1);
        target.translation = translation;
        target.error = None;
        Some(target.stream_seq)
    }

    fn apply_model_result(&mut self, incoming: &ProviderTranslation) -> bool {
        let Some(target) = self.results.iter_mut().find(|result| {
            result.provider_id == incoming.provider_id && result.model == incoming.model
                && result.revision == incoming.revision
        }) else { return false; };
        let next_seq = target.stream_seq.saturating_add(1);
        *target = incoming.clone();
        target.streaming = false;
        target.stream_seq = next_seq;
        true
    }
}

type LatestTranslation = Mutex<Option<TranslationBatch>>;

struct EnabledProvidersUpdateLock(Mutex<()>);
struct PreferencesUpdateLock(Mutex<()>);
struct PreferencesLoadFailure(bool);

#[derive(Default)]
struct TranslationWindowState {
    ready: bool,
    pending_open: Option<bool>,
    pending_error: Option<(&'static str, TranslationError)>,
}

#[derive(Default)]
struct AddProviderWindowState {
    ready: bool,
    requested: bool,
}

#[derive(Default)]
struct SettingsWindowState {
    ready: bool,
    requested: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TranslationError {
    request_id: u64,
    message: String,
}

fn handle_mouse_up(
    controller: &mut SelectionController,
    generation: u64,
    captured: CaptureOutcome,
    clicked_float: bool,
) -> StateChange {
    if clicked_float {
        return controller.clear_after_plain_click(generation, true);
    }
    match captured {
        CaptureOutcome::Detected(captured) => {
            controller.replace_selection(generation, captured.text, captured.anchor)
        }
        CaptureOutcome::Empty | CaptureOutcome::TooLong { .. } => {
            controller.clear_after_plain_click(generation, false)
        }
        CaptureOutcome::Failed(_) => controller.clear_after_plain_click(generation, false),
    }
}

#[derive(Clone, Copy, Debug)]
struct CaptureRequest {
    generation: u64,
    point: windows::Win32::Foundation::POINT,
    start_point: windows::Win32::Foundation::POINT,
}

#[derive(Default)]
struct PendingCapture {
    request: Mutex<Option<CaptureRequest>>,
    ready: Condvar,
}

impl PendingCapture {
    fn submit(&self, request: CaptureRequest) {
        let mut pending = self
            .request
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *pending = Some(request);
        self.ready.notify_one();
    }

    #[cfg(test)]
    fn take(&self) -> Option<CaptureRequest> {
        self.request
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }

    fn wait(&self) -> CaptureRequest {
        let mut pending = self
            .request
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        loop {
            if let Some(request) = pending.take() {
                return request;
            }
            pending = self
                .ready
                .wait(pending)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }
}

#[derive(Clone)]
struct CaptureScheduler {
    pending: Arc<PendingCapture>,
}

impl CaptureScheduler {
    fn start(app: AppHandle) -> Result<Self, String> {
        let pending = Arc::new(PendingCapture::default());
        let worker_pending = Arc::clone(&pending);
        thread::Builder::new()
            .name("selection-capture".into())
            .spawn(move || loop {
                let request = worker_pending.wait();
                #[cfg(debug_assertions)]
                let started = Instant::now();
                thread::sleep(Duration::from_millis(120));
                if !is_latest_generation(&app, request.generation) {
                    continue;
                }
                if !is_auto_selection_enabled(&app) {
                    dispatch_mouse_up(&app, request.generation, CaptureOutcome::Empty, false);
                    continue;
                }
                let outcome = capture_selection(request.point, request.start_point);
                #[cfg(debug_assertions)]
                eprintln!("selection-gesture elapsed_ms={}", started.elapsed().as_millis());
                dispatch_mouse_up(&app, request.generation, outcome, false);
            })
            .map_err(|error| format!("could not start selection capture worker: {error}"))?;
        Ok(Self { pending })
    }

    fn submit(&self, request: CaptureRequest) {
        self.pending.submit(request);
    }
}

fn is_latest_generation(app: &AppHandle, generation: u64) -> bool {
    let controller = app.state::<Mutex<SelectionController>>();
    let controller = controller
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    controller.is_latest_generation(generation)
}

fn point_hits_app_window(app: &AppHandle, point: windows::Win32::Foundation::POINT) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::WindowFromPoint;

    let hit_window = unsafe { WindowFromPoint(point) };
    if hit_window.is_invalid() {
        return false;
    }
    let hit_root = mouse_hook::root_window(hit_window);

    app.webview_windows().values().any(|window| {
        window
            .hwnd()
            .is_ok_and(|app_window| mouse_hook::root_window(app_window) == hit_root)
    })
}

fn selection_gesture_hits_app_window(app: &AppHandle, event: &mouse_hook::MouseUpEvent) -> bool {
    event
        .start_point
        .is_some_and(|point| point_hits_app_window(app, point))
        || point_hits_app_window(app, event.point)
}

fn apply_mouse_up(
    app: &AppHandle,
    generation: u64,
    captured: CaptureOutcome,
    clicked_float: bool,
) {
    let captured = if is_auto_selection_enabled(app) {
        captured
    } else {
        CaptureOutcome::Empty
    };
    let (change, current) = {
        let controller = app.state::<Mutex<SelectionController>>();
        let mut controller = controller.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let current = controller.is_latest_generation(generation);
        let change = handle_mouse_up(&mut controller, generation, captured.clone(), clicked_float);
        (change, current)
    };

    if !current {
        return;
    }
    match captured {
        CaptureOutcome::TooLong { characters } => eprintln!(
            "Selection ignored: {characters} characters exceeds the 12,000-character limit."
        ),
        CaptureOutcome::Failed(error) => eprintln!("Selection capture failed: {error}"),
        CaptureOutcome::Detected(_) | CaptureOutcome::Empty => {}
    }

    match change {
        StateChange::Show(selection) => {
            if let Err(error) = show_float(app, selection.anchor, selection.generation) {
                eprintln!("Selection float show failed: {error}");
            }
        }
        StateChange::Hide => {
            if let Err(error) = hide_float(app) {
                eprintln!("Selection float hide failed: {error}");
            }
        }
        StateChange::Unchanged => {}
    }
}

fn dispatch_mouse_up(
    app: &AppHandle,
    generation: u64,
    captured: CaptureOutcome,
    clicked_float: bool,
) {
    let callback_app = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        apply_mouse_up(&callback_app, generation, captured, clicked_float);
    }) {
        eprintln!("Could not dispatch selection result to the main thread: {error}");
    }
}

#[tauri::command]
fn selection_float_ready() -> FloatVisibilitySnapshot {
    current_visibility_snapshot()
}

#[tauri::command]
fn finish_selection_float_hide(app: AppHandle, seq: u64) {
    finish_hide_float_native(&app, seq);
}

fn ensure_translation_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window("main") {
        return Ok(window);
    }
    let config = app.config().app.windows.iter().find(|config| config.label == "main")
        .ok_or("Main translation window configuration is unavailable.")?;
    *app.state::<Mutex<TranslationWindowState>>().lock().unwrap_or_else(|e| e.into_inner()) =
        TranslationWindowState::default();
    WebviewWindowBuilder::from_config(app, config)
        .map_err(|error| error.to_string())?
        .build().map_err(|error| error.to_string())
}

fn emit_translation_window_open(window: &WebviewWindow, open_quick_translate: bool) -> Result<(), String> {
    let event_name = if open_quick_translate { "quick-translate:open" } else { "translation-window:open" };
    window.emit(event_name, ()).map_err(|error| error.to_string())
}

fn show_translation_window(app: &AppHandle, open_quick_translate: bool) {
    // Hotkeys call from their worker thread; rebuilding a Windows WebView must
    // run on the event-loop thread, just like tray activation.
    let callback_app = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        if let Err(error) = activate_translation_window(&callback_app, open_quick_translate) {
            eprintln!("Translation window activation failed: {error}");
        }
    }) {
        eprintln!("Could not dispatch translation window activation: {error}");
    }
}

fn activate_translation_window(app: &AppHandle, open_quick_translate: bool) -> Result<(), String> {
    let window = ensure_translation_window(app)?;
    configure_translation_window(&window)?;
    if open_quick_translate {
        ensure_quick_translate_window_height(&window);
    }
    let preferences = current_preferences(app);
    let appearance = current_window_appearance(app);
    configure_standard_window_frame(&window, appearance.dark, appearance.follow_system)?;
    window.set_always_on_top(preferences.keep_on_top).map_err(|error| error.to_string())?;
    window.unminimize().map_err(|error| error.to_string())?;
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())?;
    let ready = {
        let state = app.state::<Mutex<TranslationWindowState>>();
        let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
        state.pending_error = None;
        state.pending_open = if state.ready { None } else { Some(open_quick_translate) };
        state.ready
    };
    if ready {
        emit_translation_window_open(&window, open_quick_translate)?;
    }
    Ok(())
}

#[tauri::command]
fn translation_window_ready(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    if window.label() != "main" { return Err("Only the translation window can report readiness.".into()); }
    let (pending_open, pending_error) = {
        let state = app.state::<Mutex<TranslationWindowState>>();
        let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
        state.ready = true;
        (state.pending_open.take(), state.pending_error.take())
    };
    if let Some(open_quick_translate) = pending_open {
        emit_translation_window_open(&window, open_quick_translate)?;
    }
    if let Some((event, error)) = pending_error {
        app.emit(event, error).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn handle_resident_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if matches!(event, tauri::WindowEvent::ThemeChanged(_)) {
        sync_tray_icon_theme(window.app_handle());
    }
    if window.label() == "selection-float" {
        if let tauri::WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
            handle_float_scale_factor_changed(window, *scale_factor);
        }
    }
    if matches!(event, tauri::WindowEvent::Resized(_)) && window.label() == "settings" {
        if let Ok(maximized) = window.is_maximized() {
            let encoded = if maximized { 2 } else { 1 };
            if SETTINGS_LAST_MAXIMIZED.swap(encoded, Ordering::AcqRel) != encoded {
                let _ = window.emit_to(window.label(), "window-maximized-changed", maximized);
            }
        }
    }
    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
        if window.label() == "selection-float" {
            // Keep the resident selection-float alive and route dismissal
            // through the sequenced hide state machine so logical state stays
            // in sync with the WebView.
            api.prevent_close();
            if let Err(error) = hide_float(window.app_handle()) {
                eprintln!("Could not hide selection-float: {error}");
            }
        } else if window.label() == "main" {
            // Keep the resident translation window alive throughout the session.
            api.prevent_close();
            if let Err(error) = window.hide() {
                eprintln!("Could not hide resident window {}: {error}", window.label());
            }
        }
    }
}

fn report_translation_error(app: &AppHandle, request_id: u64, error: &str) {
    report_window_error(app, "translation-error", request_id, error);
}

fn report_window_error(app: &AppHandle, event: &'static str, request_id: u64, error: &str) {
    let payload = TranslationError {
        request_id,
        message: error.to_string(),
    };
    let callback_app = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        if let Err(error) = activate_translation_window(&callback_app, false) {
            eprintln!("Translation error window activation failed: {error}");
        }
        let ready = {
            let state = callback_app.state::<Mutex<TranslationWindowState>>();
            let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
            if !state.ready { state.pending_error = Some((event, payload.clone())); }
            state.ready
        };
        if ready {
            if let Err(error) = callback_app.emit(event, payload) {
                eprintln!("Translation error event emission failed: {error}");
            }
        }
    }) {
        eprintln!("Could not dispatch translation error: {error}");
    }
}

fn current_preferences(app: &AppHandle) -> UserPreferences {
    app.state::<Mutex<UserPreferences>>()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

#[derive(Clone, Copy)]
struct WindowAppearance {
    dark: bool,
    follow_system: bool,
}

fn current_window_appearance(app: &AppHandle) -> WindowAppearance {
    match current_preferences(app).theme_mode {
        ThemeMode::Dark => WindowAppearance {
            dark: true,
            follow_system: false,
        },
        ThemeMode::Light => WindowAppearance {
            dark: false,
            follow_system: false,
        },
        ThemeMode::System => WindowAppearance {
            dark: app
                .get_webview_window("main")
                .as_ref()
                .is_some_and(window_uses_dark_theme),
            follow_system: true,
        },
    }
}

fn is_auto_selection_enabled(app: &AppHandle) -> bool {
    current_preferences(app).auto_selection
}

fn next_translation_request_id() -> u64 {
    NEXT_TRANSLATION_REQUEST_ID.fetch_add(1, Ordering::Relaxed) + 1
}

fn resolve_translation_window_logical_width(window: &WebviewWindow, placement: FloatPlacement) -> f64 {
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

fn apply_translation_window_bounds(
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

fn compute_initial_translation_window_bounds(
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
fn position_translation_window(window: &WebviewWindow, placement: FloatPlacement) -> Result<(), String> {
    let logical_width = resolve_translation_window_logical_width(window, placement);
    apply_translation_window_bounds(window, placement, logical_width, TRANSLATION_WINDOW_MIN_HEIGHT.max(240.0))
}

fn ensure_quick_translate_window_height(window: &WebviewWindow) {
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

#[tauri::command]
fn fit_translation_window_height(
    window: WebviewWindow,
    desired_logical_height: f64,
    allow_shrink: bool,
) -> Result<HeightFitResult, String> {
    if window.label() != "main" {
        return Err("Only the translation window can auto-fit its height.".into());
    }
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
    let min_outer_height = (TRANSLATION_WINDOW_MIN_HEIGHT * scale).round().max(1.0) as u32 + frame_height;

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

fn configure_translation_window(window: &WebviewWindow) -> Result<(), String> {
    window
        .set_min_size(Some(Size::Logical(LogicalSize::new(
            TRANSLATION_WINDOW_MIN_WIDTH,
            TRANSLATION_WINDOW_MIN_HEIGHT,
        ))))
        .map_err(|error| error.to_string())?;
    window.set_resizable(true).map_err(|error| error.to_string())?;
    window.set_minimizable(true).map_err(|error| error.to_string())
}

fn publish_provider_stream(
    app: &AppHandle,
    request_id: u64,
    provider_id: &str,
    model: &str,
    revision: u64,
    update: StreamUpdate,
) {
    let translation = match update {
        StreamUpdate::Text(text) => Some(text),
        StreamUpdate::Reset => None,
    };
    let stream_seq = {
        let latest = app.state::<LatestTranslation>();
        let mut latest = latest.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(batch) = latest.as_mut().filter(|batch| batch.request_id == request_id) else {
            return;
        };
        let Some(seq) = batch.apply_model_stream(provider_id, model, revision, translation.clone()) else {
            return;
        };
        seq
    };
    let payload = TranslationStreamUpdate {
        request_id,
        provider_id: provider_id.to_string(),
        model: model.to_string(),
        revision,
        stream_seq,
        translation,
    };
    if let Err(error) = app.emit("translation-stream", payload) {
        eprintln!("Streaming translation update emission failed: {error}");
    }
}

fn publish_provider_result(
    app: &AppHandle,
    request_id: u64,
    provider_result: &ProviderTranslation,
) {
    let snapshot = {
        let latest = app.state::<LatestTranslation>();
        let mut latest = latest.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(batch) = latest.as_mut().filter(|batch| batch.request_id == request_id) else {
            return;
        };
        if !batch.apply_model_result(provider_result) { return; }
        batch.clone()
    };
    if let Err(error) = app.emit("translation-result", snapshot) {
        eprintln!("Incremental translation result emission failed: {error}");
    }
}

async fn translate_and_display(
    app: AppHandle,
    text: String,
    float_placement: Option<FloatPlacement>,
    requested_provider: Option<String>,
    requested_model: Option<String>,
    request_id: u64,
) -> Result<TranslationBatch, String> {
    let source = text.trim().to_string();
    if source.is_empty() { return Err("没有可翻译的文本。".to_string()); }
    if source.chars().count() > selection_state::MAX_SELECTION_CHARACTERS {
        return Err("单次翻译最多支持 12,000 个字符。".to_string());
    }
    let request_preferences = current_preferences(&app);
    let target_language = request_preferences.translation_direction.resolve(&source);
    let enabled_providers = apply_provider_order(
        tauri::async_runtime::spawn_blocking(enabled_providers_sync).await.map_err(|error| error.to_string())?,
        &request_preferences.provider_order,
    );
    if enabled_providers.is_empty() {
        return Err("尚未配置并启用翻译供应商，请先前往设置完成配置。".to_string());
    }
    let providers = if let Some(provider) = requested_provider.as_ref() {
        if !enabled_providers.contains(provider) {
            return Err("所选模型未启用，请重新选择。".to_string());
        }
        vec![provider.clone()]
    } else {
        enabled_providers
    };
    // Credential access runs off the async workers and failures are isolated
    // to the affected provider, rather than cancelling healthy providers.
    let (targets, mut initial_results) = tauri::async_runtime::spawn_blocking(move || {
        let mut targets = Vec::new();
        let mut errors = Vec::new();
        for provider in providers {
            match configured_provider(&provider) {
                Ok(config) => {
                    let models = match requested_model.as_ref() {
                        Some(model) if config.models.contains(model) => vec![model.clone()],
                        Some(model) => {
                            errors.push(ProviderTranslation { target_language, revision: 0, provider_id: provider, model: model.clone(), translation: None, error: Some("所选模型未配置，请重新选择。".into()), streaming: false, stream_seq: 0 });
                            continue;
                        }
                        None => config.models.clone(),
                    };
                    targets.extend(models.into_iter().map(|model| (provider.clone(), model, config.clone())));
                }
                Err(error) => {
                    errors.push(ProviderTranslation { target_language, revision: 0, provider_id: provider,
                        model: requested_model.clone().unwrap_or_default(), translation: None, error: Some(error), streaming: false, stream_seq: 0 });
                }
            }
        }
        (targets, errors)
    }).await.map_err(|error| error.to_string())?;
    initial_results.extend(targets.iter().map(|(provider, model, _)| ProviderTranslation {
        target_language,
        revision: 0,
        provider_id: provider.clone(), model: model.clone(), translation: None, error: None, streaming: true, stream_seq: 0,
    }));
    let pending_result = TranslationBatch { source: source.clone(), target_language, request_id, results: initial_results };
    {
        let latest = app.state::<LatestTranslation>();
        let mut latest = latest.lock().unwrap_or_else(|error| error.into_inner());
        if !app.state::<translation_runtime::TranslationRuntime>().begin(request_id) {
            return Err("翻译已被更新的请求替代。".into());
        }
        *latest = Some(pending_result.clone());
    }
    let window = ensure_translation_window(&app)?;
    configure_translation_window(&window)?;
    let appearance = current_window_appearance(&app);
    configure_standard_window_frame(&window, appearance.dark, appearance.follow_system)?;
    let initial_bounds = float_placement.map(|placement| {
        (
            placement,
            compute_initial_translation_window_bounds(
                &window,
                placement,
                &source,
                targets.len(),
                &request_preferences,
            ),
        )
    });
    if let Some((placement, (logical_width, logical_height))) = initial_bounds {
        apply_translation_window_bounds(&window, placement, logical_width, logical_height)?;
    }
    window.unminimize().map_err(|error| error.to_string())?;
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())?;
    window
        .set_always_on_top(request_preferences.keep_on_top)
        .map_err(|error| error.to_string())?;
    // Re-apply after showing: some Windows/WebView2 combinations adjust the
    // frame when the window becomes visible, which can move it away from the
    // float. Keeping the second application makes the side-of-button position
    // and content-fitted height deterministic.
    if let Some((placement, (logical_width, logical_height))) = initial_bounds {
        apply_translation_window_bounds(&window, placement, logical_width, logical_height)?;
    }
    app.emit("translation-started", &pending_result).map_err(|error| error.to_string())?;

    let mut pending = Vec::with_capacity(targets.len());
    for (provider, model, config) in targets {
        let request_text = source.clone();
        let task_provider = provider.clone();
        let task_model = model.clone();
        let identity = (provider.clone(), model.clone());
        let task_app = app.clone();
        let task_preferences = request_preferences.clone();
        let permits = app.state::<translation_runtime::TranslationRuntime>().permits.clone();
        let task = tokio::spawn(async move {
            let _permit = permits.acquire_owned().await.map_err(|error| error.to_string())?;
            let stream_app = task_app.clone();
            let stream_provider = task_provider.clone();
            let stream_model = task_model.clone();
            let result = match request_translation_with_config_streaming(
                task_provider, task_model, request_text, task_preferences, config, target_language,
                move |update| {
                    publish_provider_stream(&stream_app, request_id, &stream_provider, &stream_model, 0, update);
                },
            ).await {
                Ok(result) => result,
                Err(error) => ProviderTranslation {
                    target_language,
                    revision: 0,
                    provider_id: provider, model, translation: None, error: Some(error),
                    streaming: false,
                    stream_seq: 0,
                },
            };
            publish_provider_result(&task_app, request_id, &result);
            Ok::<_, String>(result)
        });
        app.state::<translation_runtime::TranslationRuntime>().track(request_id, &identity.0, &identity.1, 0, task.abort_handle());
        pending.push((identity, task));
    }
    for ((provider, model), task) in pending {
        match task.await {
            Ok(Ok(_)) => {},
            Ok(Err(error)) => {
                let result = ProviderTranslation { target_language, revision: 0, provider_id: provider, model, translation: None, error: Some(error), streaming: false, stream_seq: 0 };
                publish_provider_result(&app, request_id, &result);
            },
            Err(error) if error.is_cancelled() => {
                // A direction change supersedes only this model; the rest of the batch continues.
                if !get_latest_translation(app.clone()).is_some_and(|batch| batch.request_id == request_id) {
                    return Err("翻译已被更新的请求替代。".into());
                }
            },
            Err(error) => {
                let result = ProviderTranslation { target_language, revision: 0, provider_id: provider, model, translation: None, error: Some(format!("翻译任务失败：{error}")), streaming: false, stream_seq: 0 };
                publish_provider_result(&app, request_id, &result);
            },
        }
    }
    // Individual refreshes share this batch. Never overwrite their newer results
    // with the original requests' final aggregate.
    get_latest_translation(app).filter(|batch| batch.request_id == request_id)
        .ok_or_else(|| "翻译已被更新的请求替代。".into())
}

#[tauri::command]
async fn translate_text(app: AppHandle, text: String, provider: Option<String>, model: Option<String>) -> Result<TranslationBatch, String> {
    translate_and_display(app, text, None, provider, model, next_translation_request_id()).await
}

#[tauri::command]
async fn change_translation_target(app: AppHandle, request_id: u64, provider: String, model: String, target_language: TargetLanguage) -> Result<TranslationBatch, String> {
    retranslate_model_with_target(app, request_id, provider, model, Some(target_language)).await
}

#[tauri::command]
async fn retranslate_model(app: AppHandle, request_id: u64, provider: String, model: String) -> Result<TranslationBatch, String> {
    retranslate_model_with_target(app, request_id, provider, model, None).await
}

async fn retranslate_model_with_target(app: AppHandle, request_id: u64, provider: String, model: String, language: Option<TargetLanguage>) -> Result<TranslationBatch, String> {
    let config = tauri::async_runtime::spawn_blocking({
        let provider = provider.clone();
        move || {
            if !enabled_providers_sync().contains(&provider) {
                return Err("所选模型未启用，请重新选择。".into());
            }
            configured_provider(&provider)
        }
    }).await.map_err(|error| error.to_string())??;
    if !config.models.contains(&model) {
        return Err("所选模型未配置，请重新选择。".into());
    }
    let pending = {
        let latest = app.state::<LatestTranslation>();
        let mut latest = latest.lock().unwrap_or_else(|error| error.into_inner());
        let batch = latest.as_ref().filter(|batch| batch.request_id == request_id)
            .ok_or("翻译结果已更新，请重试。")?;
        let mut pending = batch.clone();
        pending.begin_model_refresh(&provider, &model, language)?;
        *latest = Some(pending.clone());
        pending
    };
    app.emit("translation-started", &pending).map_err(|error| error.to_string())?;
    let target = pending.results.iter().find(|result| result.provider_id == provider && result.model == model)
        .expect("refresh target exists");
    let revision = target.revision;
    let source = pending.source.clone();
    let target_language = target.target_language;
    let preferences = current_preferences(&app);
    let permits = app.state::<translation_runtime::TranslationRuntime>().permits.clone();
    let identity = (provider.clone(), model.clone());
    let stream_app = app.clone();
    let task = tokio::spawn(async move {
        let _permit = permits.acquire_owned().await.map_err(|error| error.to_string())?;
        let stream_provider = provider.clone();
        let stream_model = model.clone();
        let mut result = request_translation_with_config_streaming(
            provider.clone(), model.clone(), source, preferences, config, target_language,
            move |update| {
                publish_provider_stream(&stream_app, request_id, &stream_provider, &stream_model, revision, update);
            },
        ).await
            .unwrap_or_else(|error| ProviderTranslation { target_language, revision: 0, provider_id: provider, model, translation: None, error: Some(error), streaming: false, stream_seq: 0 });
        result.revision = revision;
        Ok::<_, String>(result)
    });
    app.state::<translation_runtime::TranslationRuntime>().track(request_id, &identity.0, &identity.1, revision, task.abort_handle());
    let translated = match task.await {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => ProviderTranslation {
            target_language,
            revision, provider_id: identity.0, model: identity.1, translation: None, error: Some(error),
            streaming: false, stream_seq: 0,
        },
        Err(error) if error.is_cancelled() => return Err("翻译已被更新的请求替代。".into()),
        Err(error) => ProviderTranslation {
            target_language,
            revision, provider_id: identity.0, model: identity.1, translation: None,
            error: Some(format!("翻译任务失败：{error}")),
            streaming: false, stream_seq: 0,
        },
    };
    publish_provider_result(&app, request_id, &translated);
    get_latest_translation(app).filter(|batch| batch.request_id == request_id)
        .ok_or_else(|| "翻译已被更新的请求替代。".into())
}

#[tauri::command]
fn get_latest_translation(app: AppHandle) -> Option<TranslationBatch> {
    app.state::<LatestTranslation>()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

#[tauri::command]
async fn save_provider_config(
    app: AppHandle,
    provider: String,
    vendor_name: Option<String>,
    api_key: String,
    base_url: String,
    model: String,
    models: Option<Vec<String>>,
) -> Result<(), String> {
    let saved_provider = provider.clone();
    let update_app = app.clone();
    let enabled_providers = tauri::async_runtime::spawn_blocking(move || {
        let update_lock = update_app.state::<EnabledProvidersUpdateLock>();
        let _guard = update_lock.0.lock().unwrap_or_else(|error| error.into_inner());
        if is_custom_provider(&provider) {
            provider_keyring_entry(&provider)?.get_password()
                .map_err(|_| "自定义供应商已删除，请重新添加。".to_string())?;
        }
        save_provider_config_sync(provider, vendor_name, api_key, base_url, model, models)?;
        Ok::<_, String>(enabled_providers_sync())
    })
    .await
    .map_err(|error| format!("保存配置任务失败：{error}"))??;
    let provider_order = current_preferences(&app).provider_order;
    let enabled_providers = apply_provider_order(enabled_providers, &provider_order);
    if enabled_providers.contains(&saved_provider) {
        app.emit("enabled-providers-changed", enabled_providers)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn get_custom_providers(app: AppHandle) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let update_lock = app.state::<EnabledProvidersUpdateLock>();
        let _guard = update_lock.0.lock().unwrap_or_else(|error| error.into_inner());
        custom_provider_ids()
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn create_custom_provider(
    app: AppHandle, vendor_name: String, api_key: String, base_url: String,
    model: String, models: Vec<String>,
) -> Result<String, String> {
    if vendor_name.trim().is_empty() { return Err("供应商名称不能为空。".into()); }
    let update_app = app.clone();
    let provider = tauri::async_runtime::spawn_blocking(move || {
        let update_lock = update_app.state::<EnabledProvidersUpdateLock>();
        let _guard = update_lock.0.lock().unwrap_or_else(|error| error.into_inner());
        let mut custom = custom_provider_ids()?;
        let provider = new_custom_provider_id()?;
        save_provider_config_sync(provider.clone(), Some(vendor_name), api_key, base_url, model, Some(models))?;
        custom.push(provider.clone());
        if let Err(error) = save_custom_provider_ids(&custom) {
            provider_keyring_entry(&provider)?.delete_credential().map_err(|rollback| format!("{error}; rollback: {rollback}"))?;
            return Err(error);
        }
        // Registration is durable before enabling. If enabling fails, keep the
        // provider visible and editable instead of orphaning its credentials.
        let mut providers = enabled_providers_sync();
        providers.push(provider.clone());
        let enabled = save_enabled_providers_sync(&providers);
        Ok::<_, String>((provider, enabled))
    }).await.map_err(|error| error.to_string())??;
    let providers = get_enabled_providers(app.clone()).await;
    app.emit("enabled-providers-changed", providers).map_err(|error| error.to_string())?;
    app.emit("provider-config-created", &provider.0).map_err(|error| error.to_string())?;
    // A saved provider is a successful creation even if it could not be enabled.
    // The settings toggle reflects persisted state and permits retrying enable.
    if let Err(error) = provider.1 { eprintln!("Custom provider saved but enable failed: {error}"); }
    Ok(provider.0)
}

#[tauri::command]
async fn get_provider_config(provider: String) -> Result<Option<ProviderConfigResponse>, String> {
    tauri::async_runtime::spawn_blocking(move || provider_config_for_editor(&provider))
    .await
    .map_err(|error| format!("读取配置任务失败：{error}"))?
}

#[tauri::command]
async fn get_provider_summaries(providers: Vec<String>) -> Result<Vec<ProviderSummaryResponse>, String> {
    let tasks = providers.into_iter().map(|provider_id| {
        tauri::async_runtime::spawn_blocking(move || {
            let (vendor_name, models, error) = match provider_config_for_editor(&provider_id) {
                Ok(Some(config)) => (config.vendor_name, config.models, None),
                Ok(None) => (String::new(), Vec::new(), None),
                Err(error) => (String::new(), Vec::new(), Some(error)),
            };
            ProviderSummaryResponse { provider_id, vendor_name, models, error }
        })
    }).collect::<Vec<_>>();
    let mut summaries = Vec::with_capacity(tasks.len());
    for task in tasks {
        summaries.push(task.await.map_err(|error| format!("读取模型摘要任务失败：{error}"))?);
    }
    Ok(summaries)
}

#[tauri::command]
async fn delete_custom_provider(app: AppHandle, provider: String) -> Result<Vec<String>, String> {
    if !is_custom_provider(&provider) {
        return Err("只能删除用户添加的自定义供应商。".to_string());
    }
    let update_app = app.clone();
    let provider_order = current_preferences(&app).provider_order;
    let (providers, reset_active_provider) = tauri::async_runtime::spawn_blocking(move || {
        let update_lock = update_app.state::<EnabledProvidersUpdateLock>();
        let _guard = update_lock.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut custom = custom_provider_ids()?;
        custom.retain(|id| id != &provider);
        let mut providers = enabled_providers_sync();
        providers.retain(|item| item != &provider);
        let providers = apply_provider_order(providers, &provider_order);
        let reset_active_provider = active_provider_sync() == provider;
        custom_providers::persist_deletion(&provider, &providers, &custom, reset_active_provider)?;
        Ok::<_, String>((providers, reset_active_provider))
    })
    .await
    .map_err(|error| format!("删除自定义供应商任务失败：{error}"))??;
    app.emit("enabled-providers-changed", &providers)
        .map_err(|error| error.to_string())?;
    if reset_active_provider {
        app.emit("active-provider-changed", serde_json::json!({
            "providerId": "deepseek",
            "model": DEEPSEEK_MODEL,
        }))
        .map_err(|error| error.to_string())?;
    }
    Ok(providers)
}

#[tauri::command]
async fn test_provider_connection(
    app: AppHandle,
    provider: String,
    api_key: String,
    base_url: String,
    model: String,
) -> Result<ConnectionTestResult, String> {
    if !supported_provider(&provider) {
        return Err(format!("不支持的 AI 提供商：{provider}"));
    }
    let key = provider_api_key(&provider, &api_key);
    let started = Instant::now();
    let preferences = current_preferences(&app);
    send_connection_test(&provider, &key, &base_url, &model, &preferences).await?;
    Ok(ConnectionTestResult {
        latency_ms: started.elapsed().as_millis(),
        message: "连接成功".to_string(),
    })
}

#[tauri::command]
async fn fetch_provider_models(
    app: AppHandle,
    provider: String,
    api_key: String,
    base_url: String,
    use_stored_key: Option<bool>,
) -> Result<Vec<String>, String> {
    if !supported_provider(&provider) {
        return Err(format!("不支持的 AI 提供商：{provider}"));
    }
    let key = if use_stored_key.unwrap_or(true) {
        provider_api_key(&provider, &api_key)
    } else {
        api_key.trim().to_string()
    };
    let preferences = current_preferences(&app);
    fetch_models(&provider, &key, &base_url, &preferences).await
}

#[tauri::command]
async fn get_enabled_providers(app: AppHandle) -> Vec<String> {
    let provider_order = current_preferences(&app).provider_order;
    tauri::async_runtime::spawn_blocking(move || {
        apply_provider_order(enabled_providers_sync(), &provider_order)
    })
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn set_provider_enabled(
    app: AppHandle,
    provider: String,
    enabled: bool,
) -> Result<Vec<String>, String> {
    let update_app = app.clone();
    let provider_order = current_preferences(&app).provider_order;
    let providers = tauri::async_runtime::spawn_blocking(move || {
        let update_lock = update_app.state::<EnabledProvidersUpdateLock>();
        let _guard = update_lock.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !supported_provider(&provider) {
            return Err(format!("不支持的 AI 提供商：{provider}"));
        }
        let mut providers = enabled_providers_sync();
        if enabled {
            configured_provider(&provider)?;
            if !providers.contains(&provider) {
                providers.push(provider);
            }
        } else {
            providers.retain(|item| item != &provider);
        }
        let providers = apply_provider_order(providers, &provider_order);
        save_enabled_providers_sync(&providers)?;
        Ok(providers)
    })
    .await
    .map_err(|error| format!("更新启用模型任务失败：{error}"))??;
    app.emit("enabled-providers-changed", &providers)
        .map_err(|error| error.to_string())?;
    Ok(providers)
}

#[tauri::command]
fn get_preferences(app: AppHandle) -> Result<UserPreferences, String> {
    if app.state::<PreferencesLoadFailure>().0 {
        return Err("无法读取已保存的界面偏好。请重新启动应用后重试，避免覆盖原有设置。".into());
    }
    Ok(current_preferences(&app))
}

#[tauri::command]
async fn test_proxy_connection(app: AppHandle, url: String) -> Result<String, String> {
    let target = url.trim();
    let parsed = reqwest::Url::parse(target)
        .map_err(|_| "测试地址格式无效。".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("测试地址必须是有效的 HTTP 或 HTTPS 地址。".to_string());
    }
    let preferences = current_preferences(&app);
    if preferences.proxy_mode == ProxyMode::Disabled {
        return Err("请先选择系统或自定义代理。".to_string());
    }
    let client = shared_http_client(&preferences)?;
    let response = client.get(parsed).timeout(Duration::from_secs(15)).send().await
        .map_err(|error| format!("代理连接失败：{}", translation::response::format_send_error(error)))?;
    let status = response.status();
    match status.as_u16() {
        407 => Err("代理服务器要求身份验证，请检查用户名和密码。".to_string()),
        502..=504 => Err(format!("代理未能连接目标地址（HTTP {}）。", status.as_u16())),
        400..=499 => Ok(format!(
            "代理连接成功，目标地址返回 HTTP {}（目标可能需要身份验证）。",
            status.as_u16()
        )),
        _ if status.is_server_error() => Err(format!(
            "已连接代理，但目标地址返回 HTTP {}。",
            status.as_u16()
        )),
        _ => Ok(format!("代理连接成功（HTTP {}）", status.as_u16())),
    }
}

#[tauri::command]
async fn set_user_preference(
    app: AppHandle,
    preference: String,
    value: serde_json::Value,
) -> Result<UserPreferences, String> {
    if app.state::<PreferencesLoadFailure>().0 {
        return Err("无法读取已保存的界面偏好。请重新启动应用后重试，避免覆盖原有设置。".into());
    }
    let updates_provider_order = preference == "providerOrder";
    let updates_auto_selection = matches!(preference.as_str(), "autoSelection" | "toggleAutoSelection");
    let update_app = app.clone();
    let preferences = tauri::async_runtime::spawn_blocking(move || {
        let update_lock = update_app.state::<PreferencesUpdateLock>();
        let _guard = update_lock.0.lock().unwrap_or_else(|error| error.into_inner());
        let mut updated = current_preferences(&update_app);
        let shortcut_action = match preference.as_str() {
            "selectionShortcut" => Some(shortcuts::Action::Selection),
            "screenshotShortcut" => Some(shortcuts::Action::Screenshot),
            "quickTranslateShortcut" => Some(shortcuts::Action::QuickTranslate),
            _ => None,
        };
        let old_shortcut = match preference.as_str() {
            "screenshotShortcut" => updated.screenshot_shortcut.clone(),
            "quickTranslateShortcut" => updated.quick_translate_shortcut.clone(),
            _ => updated.selection_shortcut.clone(),
        };
        match preference.as_str() {
            "defaultOcrEngine" => {
                updated.default_ocr_engine = serde_json::from_value(value)
                    .map_err(|_| "默认 OCR 必须是微信 OCR 或 RapidOCR。")?;
            }
            "translationDirection" => {
                updated.translation_direction = serde_json::from_value(value)
                    .map_err(|_| "翻译方向必须是智能中英互译、中文或英文。")?;
            }
            "toggleAutoSelection" => updated.auto_selection = !updated.auto_selection,
            "selectionShortcut" | "screenshotShortcut" | "quickTranslateShortcut" => {
                let value = value.as_str().ok_or("快捷键格式错误。")?;
                let shortcut = shortcuts::parse(value)?.name;
                let shortcuts = [("selectionShortcut", &updated.selection_shortcut),
                    ("screenshotShortcut", &updated.screenshot_shortcut), ("quickTranslateShortcut", &updated.quick_translate_shortcut)];
                if shortcuts.iter().any(|(name, other)| *name != preference && *other == &shortcut) {
                    return Err("不同翻译功能不能使用相同的快捷键。".into());
                }
                update_app.try_state::<shortcuts::Shortcuts>().ok_or("快捷键服务不可用，请重启软件。")?
                    .set(shortcut_action.ok_or("快捷键类型无效。")?, &shortcut)?;
                match preference.as_str() {
                    "screenshotShortcut" => updated.screenshot_shortcut = shortcut,
                    "quickTranslateShortcut" => updated.quick_translate_shortcut = shortcut,
                    _ => updated.selection_shortcut = shortcut,
                }
            }
            "autoSelection" => {
                updated.auto_selection = value.as_bool()
                    .ok_or_else(|| "autoSelection must be a boolean".to_string())?;
            }
            "keepOnTop" => {
                updated.keep_on_top = value.as_bool()
                    .ok_or_else(|| "keepOnTop must be a boolean".to_string())?;
            }
            "quickTranslateProvider" => {
                updated.quick_translate_provider = if value.is_null() {
                    None
                } else {
                    let provider = value.as_str()
                        .ok_or_else(|| "quickTranslateProvider must be a provider id or null".to_string())?;
                    if !supported_provider(provider) {
                        return Err(format!("Unsupported AI provider: {provider}"));
                    }
                    Some(provider.to_string())
                };
            }
            "quickTranslateModel" => {
                updated.quick_translate_model = if value.is_null() {
                    None
                } else {
                    let model = value.as_str()
                        .ok_or_else(|| "quickTranslateModel must be a model name or null".to_string())?
                        .trim();
                    if model.is_empty() {
                        return Err("quickTranslateModel must not be empty".to_string());
                    }
                    Some(model.to_string())
                };
            }
            "themeMode" => {
                updated.theme_mode = match value.as_str() {
                    Some("light") => ThemeMode::Light,
                    Some("dark") => ThemeMode::Dark,
                    Some("system") => ThemeMode::System,
                    _ => return Err("themeMode must be light, dark, or system".to_string()),
                };
            }
            "sourceFontSize" => {
                let size = value.as_u64()
                    .ok_or_else(|| "sourceFontSize must be an integer".to_string())?;
                if !(12..=20).contains(&size) {
                    return Err("sourceFontSize must be between 12 and 20".to_string());
                }
                updated.source_font_size = size as u8;
            }
            "translationFontSize" => {
                let size = value.as_u64()
                    .ok_or_else(|| "translationFontSize must be an integer".to_string())?;
                if !(12..=20).contains(&size) {
                    return Err("translationFontSize must be between 12 and 20".to_string());
                }
                updated.translation_font_size = size as u8;
            }
            "proxyMode" => {
                updated.proxy_mode = match value.as_str() {
                    Some("system") => ProxyMode::System,
                    Some("disabled") => ProxyMode::Disabled,
                    Some("custom") => ProxyMode::Custom,
                    _ => {
                        return Err(
                            "proxyMode must be system, disabled, or custom".to_string(),
                        )
                    }
                };
            }
            "proxyType" => {
                updated.proxy_type = match value.as_str() {
                    Some("http") => ProxyType::Http,
                    Some("https") => ProxyType::Https,
                    Some("socks4") => ProxyType::Socks4,
                    Some("socks5") => ProxyType::Socks5,
                    _ => return Err("proxyType must be http, https, socks4, or socks5".to_string()),
                };
            }
            "proxyHost" => {
                updated.proxy_host = value.as_str()
                    .ok_or_else(|| "proxyHost must be a string".to_string())?
                    .trim().to_string();
            }
            "proxyPort" => {
                updated.proxy_port = value.as_str()
                    .ok_or_else(|| "proxyPort must be a string".to_string())?
                    .trim().to_string();
            }
            "proxyUsername" => {
                updated.proxy_username = value.as_str()
                    .ok_or_else(|| "proxyUsername must be a string".to_string())?
                    .to_string();
            }
            "proxyPassword" => {
                updated.proxy_password = value.as_str()
                    .ok_or_else(|| "proxyPassword must be a string".to_string())?
                    .to_string();
            }
            "proxyBypass" => {
                updated.proxy_bypass = value.as_str()
                    .ok_or_else(|| "proxyBypass must be a string".to_string())?
                    .trim().to_string();
            }
            "proxyTestUrl" => {
                updated.proxy_test_url = value.as_str()
                    .ok_or_else(|| "proxyTestUrl must be a string".to_string())?
                    .trim().to_string();
            }
            "providerOrder" => {
                updated.provider_order = normalize_provider_order(&value)?;
            }
            _ => return Err(format!("Unsupported user preference: {preference}")),
        }
        updated.preference_version = USER_PREFERENCES_VERSION;
        if let Err(error) = save_preferences_sync(&updated) {
            if let Some(action) = shortcut_action {
                if let Err(restore_error) = update_app.state::<shortcuts::Shortcuts>().set(action, &old_shortcut) {
                    eprintln!("Shortcut rollback failed: {restore_error}");
                }
            }
            return Err(error);
        }
        *update_app.state::<Mutex<UserPreferences>>().lock()
            .unwrap_or_else(|error| error.into_inner()) = updated.clone();
        Ok(updated)
    })
        .await
        .map_err(|error| format!("Preference update task failed: {error}"))??;

    let window_result = if let Some(window) = app.get_webview_window("main") {
        window
            .set_always_on_top(preferences.keep_on_top)
            .map_err(|error| error.to_string())
    } else {
        Ok(())
    };
    if !preferences.auto_selection {
        if let Err(error) = hide_float(&app) {
            eprintln!("Selection float hide failed after disabling auto selection: {error}");
        }
    }
    app.emit("preferences-changed", &preferences)
        .map_err(|error| error.to_string())?;
    if updates_auto_selection {
        let tray_app = app.clone();
        let callback_app = tray_app.clone();
        if let Err(error) = tray_app.run_on_main_thread(move || {
            if is_auto_selection_enabled(&callback_app) {
                if let Err(error) = initialize_selection_float(&callback_app) {
                    eprintln!("Selection float initialization failed: {error}");
                }
            }
            if let Err(error) = refresh_tray_auto_selection(&callback_app, is_auto_selection_enabled(&callback_app)) {
                eprintln!(
                    "Tray menu refresh failed after auto selection preference change: {error}"
                );
            }
        }) {
            eprintln!("Could not schedule tray menu refresh: {error}");
        }
    }
    if updates_provider_order {
        let provider_order = preferences.provider_order.clone();
        if let Ok(providers) = tauri::async_runtime::spawn_blocking(move || {
            apply_provider_order(enabled_providers_sync(), &provider_order)
        })
        .await
        {
            app.emit("enabled-providers-changed", providers)
                .map_err(|error| error.to_string())?;
        }
    }
    window_result?;
    Ok(preferences)
}

#[tauri::command]
fn hide_window(app: AppHandle) -> Result<(), String> {
    app.get_webview_window("main").ok_or_else(|| "未找到结果窗口。".to_string())?
        .hide().map_err(|error| error.to_string())
}

#[tauri::command]
fn minimize_window(window: WebviewWindow) -> Result<(), String> {
    window.minimize().map_err(|error| error.to_string())
}

#[tauri::command]
fn toggle_maximize_window(window: WebviewWindow) -> Result<bool, String> {
    let maximized = window.is_maximized().map_err(|error| error.to_string())?;
    let target = !maximized;
    #[cfg(target_os = "windows")]
    {
        desktop::native_frame::set_window_maximized(&window, target)?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        if target {
            window.maximize().map_err(|error| error.to_string())?;
        } else {
            window.unmaximize().map_err(|error| error.to_string())?;
        }
    }
    Ok(target)
}

#[tauri::command]
fn is_window_maximized(window: WebviewWindow) -> Result<bool, String> {
    let maximized = window.is_maximized().map_err(|error| error.to_string())?;
    if window.label() == "settings" {
        SETTINGS_LAST_MAXIMIZED.store(if maximized { 2 } else { 1 }, Ordering::Release);
    }
    Ok(maximized)
}

#[tauri::command]
fn set_window_appearance(
    window: WebviewWindow,
    dark: bool,
    follow_system: bool,
) -> Result<(), String> {
    update_standard_window_appearance(&window, dark, follow_system)
}

fn show_settings_window(app: &AppHandle) -> Result<(), String> {
    ensure_settings_window(app, true)
}

fn reveal_settings_window(app: &AppHandle, window: &WebviewWindow) -> Result<(), String> {
    let appearance = current_window_appearance(app);
    let dark = appearance.dark;
    let follow_system = appearance.follow_system;
    let maximized = window.is_maximized().unwrap_or(false);
    if !maximized {
        fit_resizable_window(
            window,
            SETTINGS_WINDOW_WIDTH,
            SETTINGS_WINDOW_HEIGHT,
            SETTINGS_WINDOW_MIN_WIDTH,
            SETTINGS_WINDOW_MIN_HEIGHT,
            true,
        )?;
    }
    window.set_resizable(true).map_err(|error| error.to_string())?;
    window.set_minimizable(true).map_err(|error| error.to_string())?;
    window.set_maximizable(true).map_err(|error| error.to_string())?;
    configure_standard_window_frame(window, dark, follow_system)?;
    window.set_always_on_top(false).map_err(|error| error.to_string())?;
    window.unminimize().map_err(|error| error.to_string())?;
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())?;
    Ok(())
}

fn ensure_settings_window(app: &AppHandle, requested: bool) -> Result<(), String> {
    let state = app.state::<Mutex<SettingsWindowState>>();
    let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(window) = app.get_webview_window("settings") {
        if requested {
            state.requested = true;
            if state.ready {
                reveal_settings_window(app, &window)?;
                state.requested = false;
            }
        }
        return Ok(());
    }

    *state = SettingsWindowState { ready: false, requested };
    SETTINGS_LAST_MAXIMIZED.store(0, Ordering::Release);
    let appearance = current_window_appearance(app);
    let dark = appearance.dark;
    let follow_system = appearance.follow_system;

    let window = WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("index.html".into()))
        .inner_size(SETTINGS_WINDOW_WIDTH, SETTINGS_WINDOW_HEIGHT)
        .min_inner_size(SETTINGS_WINDOW_MIN_WIDTH, SETTINGS_WINDOW_MIN_HEIGHT)
        .title("Duuink 设置")
        .decorations(false)
        .shadow(true)
        .transparent(false)
        .background_color(standard_window_background(dark))
        .theme(if follow_system {
            None
        } else {
            Some(if dark { Theme::Dark } else { Theme::Light })
        })
        .always_on_top(false)
        .skip_taskbar(false)
        .minimizable(true)
        .maximizable(true)
        .resizable(true)
        .focused(false)
        .visible(false)
        .on_page_load(move |window, payload| {
            if matches!(payload.event(), PageLoadEvent::Finished) {
                let resolved_dark = if follow_system {
                    window_uses_dark_theme(&window)
                } else {
                    dark
                };
                if let Err(error) = configure_standard_window_frame(
                    &window,
                    resolved_dark,
                    follow_system,
                ) {
                    eprintln!("Settings custom frame refresh failed: {error}");
                }
                if !window.is_maximized().unwrap_or(false) {
                    if let Err(error) = fit_resizable_window(
                        &window,
                        SETTINGS_WINDOW_WIDTH,
                        SETTINGS_WINDOW_HEIGHT,
                        SETTINGS_WINDOW_MIN_WIDTH,
                        SETTINGS_WINDOW_MIN_HEIGHT,
                        false,
                    ) {
                        eprintln!("Settings window sizing failed: {error}");
                    }
                }
                if let Err(error) = window.set_always_on_top(false) {
                    eprintln!("Settings window topmost reset after page load failed: {error}");
                }
            }
        })
        .build()
        .map_err(|error| error.to_string())?;
    configure_standard_window_frame(&window, dark, follow_system)
}

fn center_child_window(child: &WebviewWindow, parent: &WebviewWindow) -> Result<(), String> {
    let parent_position = parent.outer_position().map_err(|error| error.to_string())?;
    let parent_size = parent.outer_size().map_err(|error| error.to_string())?;
    let child_size = child.outer_size().map_err(|error| error.to_string())?;
    let x = parent_position.x
        + (parent_size.width.saturating_sub(child_size.width) / 2) as i32;
    let y = parent_position.y
        + (parent_size.height.saturating_sub(child_size.height) / 2) as i32;
    child
        .set_position(Position::Physical(PhysicalPosition::new(x, y)))
        .map_err(|error| error.to_string())
}

fn show_add_provider_window(app: &AppHandle, requested: bool) -> Result<(), String> {
    let state = app.state::<Mutex<AddProviderWindowState>>();
    let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(window) = app.get_webview_window("add-provider") {
        if requested {
            state.requested = true;
            if state.ready {
                reveal_add_provider_window(app, &window)?;
            }
        }
        return Ok(());
    }
    *state = AddProviderWindowState { ready: false, requested };
    let appearance = current_window_appearance(app);
    let dark = appearance.dark;
    let follow_system = appearance.follow_system;

    let settings_parent = app.get_webview_window("settings");
    let builder = WebviewWindowBuilder::new(app, "add-provider", WebviewUrl::App("index.html".into()))
        .inner_size(ADD_PROVIDER_WINDOW_WIDTH, ADD_PROVIDER_WINDOW_HEIGHT)
        .min_inner_size(ADD_PROVIDER_WINDOW_MIN_WIDTH, ADD_PROVIDER_WINDOW_MIN_HEIGHT)
        .title("添加自定义供应商")
        .decorations(false)
        .shadow(true)
        .transparent(false)
        .background_color(standard_window_background(dark))
        .theme(if follow_system {
            None
        } else {
            Some(if dark { Theme::Dark } else { Theme::Light })
        })
        .always_on_top(false)
        .skip_taskbar(true)
        .minimizable(false)
        .resizable(true)
        .focused(false)
        .visible(false);
    let builder = if let Some(parent) = settings_parent.as_ref() {
        builder.parent(parent).map_err(|error| error.to_string())?
    } else {
        builder
    };
    let window = builder
        .build()
        .map_err(|error| error.to_string())?;
    configure_standard_window_frame(&window, dark, follow_system)
}

fn spawn_settings_window(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        if let Err(error) = show_settings_window(&app) {
            eprintln!("Could not open settings window from the tray menu: {error}");
        }
    });
}

#[tauri::command]
async fn open_settings_window(app: AppHandle) -> Result<(), String> {
    show_settings_window(&app)
}

#[tauri::command]
fn settings_window_ready(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("Only the settings window can report readiness.".to_string());
    }
    let state = app.state::<Mutex<SettingsWindowState>>();
    let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    state.ready = true;
    if state.requested {
        reveal_settings_window(&app, &window)?;
        state.requested = false;
    }
    Ok(())
}

#[tauri::command]
async fn open_add_provider_window(app: AppHandle) -> Result<(), String> {
    show_add_provider_window(&app, true)
}

#[tauri::command]
async fn add_provider_window_ready(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    if window.label() != "add-provider" {
        return Err("仅添加供应商窗口可以报告就绪。".to_string());
    }
    let state = app.state::<Mutex<AddProviderWindowState>>();
    let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    state.ready = true;
    if state.requested {
        reveal_add_provider_window(&app, &window)?;
    }
    Ok(())
}

fn reveal_add_provider_window(app: &AppHandle, window: &WebviewWindow) -> Result<(), String> {
    let appearance = current_window_appearance(app);
    configure_standard_window_frame(window, appearance.dark, appearance.follow_system)?;
    if let Some(parent) = app.get_webview_window("settings") {
        center_child_window(window, &parent)?;
    } else {
        window.center().map_err(|error| error.to_string())?;
    }
    fit_resizable_window(
        window,
        ADD_PROVIDER_WINDOW_WIDTH,
        ADD_PROVIDER_WINDOW_HEIGHT,
        ADD_PROVIDER_WINDOW_MIN_WIDTH,
        ADD_PROVIDER_WINDOW_MIN_HEIGHT,
        true,
    )?;
    window.set_resizable(true).map_err(|error| error.to_string())?;
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())
}

#[tauri::command]
async fn return_to_settings_window(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("add-provider") {
        let state = app.state::<Mutex<AddProviderWindowState>>();
        let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        window.hide().map_err(|error| error.to_string())?;
        *state = AddProviderWindowState::default();
        // Reset drafts and pending frontend work while retaining the native WebView.
        window.reload().map_err(|error| error.to_string())?;
    }
    show_settings_window(&app)
}

#[tauri::command]
fn hide_settings_window(app: AppHandle) -> Result<(), String> {
    app.get_webview_window("settings")
        .ok_or_else(|| "未找到设置窗口".to_string())?
        .hide()
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn translate_selection_float(app: AppHandle) -> Result<(), String> {
    let request_id = next_translation_request_id();
    let selection = {
        let controller = app.state::<Mutex<SelectionController>>();
        let mut controller = controller.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        controller.take_for_translation()
    };
    let Some(selection) = selection else {
        let error = "没有待翻译的选中文本。".to_string();
        report_translation_error(&app, request_id, &error);
        return Err(error);
    };

    let text = selection.text.clone();
    let float_placement = match capture_float_placement(&app) {
        Ok(placement) => Some(placement),
        Err(error) => {
            eprintln!("Selection float placement capture failed: {error}");
            None
        }
    };
    if let Err(error) = hide_float_immediately(&app).await {
        eprintln!("Selection float hide failed before translation: {error}");
    }
    match translate_and_display(app.clone(), text, float_placement, None, None, request_id).await {
        Ok(_) => Ok(()),
        Err(error) => {
            if NEXT_TRANSLATION_REQUEST_ID.load(Ordering::Relaxed) != request_id {
                return Ok(());
            }
            let restored = {
                let controller = app.state::<Mutex<SelectionController>>();
                let mut controller = controller.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                controller.restore_after_translation_failure(selection.clone())
            };
            if restored {
                let restore_app = app.clone();
                let restore_anchor = selection.anchor.clone();
                let restore_generation = selection.generation;
                if let Err(show_error) = app.run_on_main_thread(move || {
                    if let Err(error) = show_float(&restore_app, restore_anchor, restore_generation) {
                        eprintln!("Selection float restore failed after translation error: {error}");
                    }
                }) {
                    eprintln!("Selection float restore dispatch failed after translation error: {show_error}");
                }
            }
            // The error window is shown without a translation request, so it
            // never reaches translate_and_display; position it next to the
            // float here so every float-initiated window opens beside the
            // button, including failures.
            if let (Some(placement), Some(window)) = (float_placement, app.get_webview_window("main")) {
                if let Err(position_error) = position_translation_window(&window, placement) {
                    eprintln!("Translation error window positioning failed: {position_error}");
                }
            }
            report_translation_error(&app, request_id, &error);
            Err(error)
        }
    }
}

#[tauri::command]
async fn screenshot_translate(app: AppHandle) -> Result<(), String> {
    let capture_guard = screenshot::CaptureGuard::acquire()?;
    struct RestoreWindows(Vec<WebviewWindow>);
    impl Drop for RestoreWindows {
        fn drop(&mut self) { for window in &self.0 { let _ = window.show(); } }
    }
    struct CaptureStatus(AppHandle);
    impl Drop for CaptureStatus {
        fn drop(&mut self) { let _ = self.0.emit("screenshot-status", "idle"); }
    }
    let status = CaptureStatus(app.clone());
    let request_id = next_translation_request_id();
    app.state::<Mutex<SelectionController>>().lock().unwrap_or_else(|e| e.into_inner()).begin_selection_capture();
    let _ = hide_float_immediately(&app).await;
    let mut hidden = RestoreWindows(Vec::new());
    for label in ["main", "settings", "add-provider"] {
        if let Some(window) = app.get_webview_window(label) {
            if window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false) {
                let (sender, receiver) = tokio::sync::oneshot::channel();
                let capture_window = window.clone();
                // Tauri hide() otherwise only queues work on the UI thread. Wait
                // for the actual hide and DWM presentation before freezing pixels.
                window.run_on_main_thread(move || {
                    let result = capture_window.hwnd().map_err(|error| error.to_string())
                        // add-provider already disables transitions in native_frame.
                        .and_then(|hwnd| screenshot::hide_without_transition(hwnd, capture_window.label() == "add-provider",
                            || capture_window.hide().map_err(|error| error.to_string())));
                    let _ = sender.send(result);
                }).map_err(|error| error.to_string())?;
                hidden.0.push(window);
                receiver.await.map_err(|error| error.to_string())??;
            }
        }
    }
    let _ = app.emit("screenshot-status", "selecting");
    let captured = tauri::async_runtime::spawn_blocking(screenshot::capture).await.map_err(|e| e.to_string())?;
    let image = match captured {
        Ok(Some(image)) => image,
        Ok(None) => return Ok(()),
        Err(error) => { drop(hidden); report_screenshot_error(&app, request_id, &error); return Err(error); }
    };
    drop(hidden);
    if NEXT_TRANSLATION_REQUEST_ID.load(Ordering::Relaxed) != request_id { return Ok(()); }
    show_translation_window(&app, false);
    let _ = app.emit("screenshot-status", "recognizing");
    let ocr_app = app.clone();
    let recognized = tauri::async_runtime::spawn_blocking(move || enhanced_ocr::recognize(&ocr_app, image)).await
        .map_err(|error| format!("截图识别任务失败：{error}")).and_then(|result| result);
    drop(status);
    drop(capture_guard);
    if NEXT_TRANSLATION_REQUEST_ID.load(Ordering::Relaxed) != request_id { return Ok(()); }
    let result = match recognized {
        Ok(text) => translate_and_display(app.clone(), text, None, None, None, request_id).await.map(|_| ()),
        Err(error) => Err(error),
    };
    if NEXT_TRANSLATION_REQUEST_ID.load(Ordering::Relaxed) != request_id { return Ok(()); }
    if let Err(error) = &result {
        report_screenshot_error(&app, request_id, error);
    }
    result
}

fn trigger_screenshot(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        if let Err(error) = screenshot_translate(app).await { eprintln!("Screenshot translation failed: {error}"); }
    });
}

fn report_screenshot_error(app: &AppHandle, request_id: u64, message: &str) {
    // OCR failures do not replace the displayed translation or invalidate its model controls.
    report_window_error(app, "screenshot-error", request_id, message);
}

fn trigger_selection_shortcut(app: AppHandle, shortcut: String) {
    if screenshot::is_active() { return; }
    use std::sync::atomic::AtomicBool;
    use windows::Win32::{Foundation::POINT, System::Threading::GetCurrentProcessId,
        UI::{Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU, VK_CONTROL, VK_SHIFT},
            WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId}}};
    static BUSY: AtomicBool = AtomicBool::new(false);
    let foreground = unsafe { GetForegroundWindow() };
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(foreground, Some(&mut process)); }
    if foreground.is_invalid() { return; }
    if process == unsafe { GetCurrentProcessId() } {
        let _ = app.emit_to("settings", "shortcut-recorded", shortcut);
        return;
    }
    if BUSY.swap(true, Ordering::AcqRel) { return; }
    let foreground_value = foreground.0 as isize;
    tauri::async_runtime::spawn(async move {
        struct Reset;
        impl Drop for Reset { fn drop(&mut self) { BUSY.store(false, Ordering::Release); } }
        let reset = Reset;
        let previous_request_id = NEXT_TRANSLATION_REQUEST_ID.load(Ordering::Relaxed);
        let captured = tauri::async_runtime::spawn_blocking(move || {
            // Ctrl+C fallback must run after the hotkey modifiers are released.
            let started = Instant::now();
            while [VK_MENU, VK_CONTROL, VK_SHIFT].iter().any(|key| unsafe { GetAsyncKeyState(key.0 as i32) } < 0) {
                if started.elapsed() > Duration::from_secs(2) { return None; }
                thread::sleep(Duration::from_millis(15));
            }
            if unsafe { GetForegroundWindow() }.0 as isize != foreground_value { return None; }
            let mut point = POINT::default();
            if unsafe { GetCursorPos(&mut point) }.is_err() { return None; }
            let outcome = windows_selection::capture_keyboard_selection(point);
            if unsafe { GetForegroundWindow() }.0 as isize != foreground_value { return None; }
            Some(outcome)
        }).await;
        drop(reset);
        if matches!(captured, Ok(None)) || NEXT_TRANSLATION_REQUEST_ID.load(Ordering::Relaxed) != previous_request_id { return; }
        let request_id = next_translation_request_id();
        let error = match captured {
            Ok(Some(CaptureOutcome::Detected(selection))) => {
                app.state::<Mutex<SelectionController>>().lock().unwrap_or_else(|e| e.into_inner()).begin_selection_capture();
                let _ = hide_float(&app);
                translate_and_display(app.clone(), selection.text, None, None, None, request_id).await.err()
            }
            Ok(Some(CaptureOutcome::Empty)) => Some("请先选中需要翻译的文本，再按划词翻译快捷键。".into()),
            Ok(Some(CaptureOutcome::TooLong { .. })) => Some("选中文本过长，请缩小选区后重试。".into()),
            Ok(Some(CaptureOutcome::Failed(error))) => Some(format!("无法读取选中文本：{error}")),
            Err(error) => Some(format!("选区读取失败：{error}")),
            Ok(None) => None,
        };
        if let Some(error) = error {
            if NEXT_TRANSLATION_REQUEST_ID.load(Ordering::Relaxed) == request_id { report_translation_error(&app, request_id, &error); }
        }
    });
}

fn toggle_auto_selection(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = set_user_preference(app, "toggleAutoSelection".into(), serde_json::Value::Null).await {
            eprintln!("Auto selection preference save failed: {error}");
        }
    });
}

fn open_quick_translate_from_tray(app: &AppHandle) {
    show_translation_window(app, true);
}

fn initialize_selection_float(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window("selection-float").is_some() { return Ok(()); }
    let window =
        WebviewWindowBuilder::new(app, "selection-float", WebviewUrl::App("index.html".into()))
            .inner_size(FLOAT_SIZE as f64, FLOAT_SIZE as f64)
            .min_inner_size(FLOAT_SIZE as f64, FLOAT_SIZE as f64)
            .max_inner_size(FLOAT_SIZE as f64, FLOAT_SIZE as f64)
            .title("")
            .decorations(false)
            .shadow(false)
            .transparent(true)
            .background_color(Color(0, 0, 0, 0))
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .focusable(false)
            .visible(false)
            .build()
            .map_err(|error| error.to_string())?;

    let result = (|| {
        let float_window = window.hwnd().map_err(|error| error.to_string())?;
        let scale_factor = window.scale_factor().map_err(|error| error.to_string())?;
        shape_float_window_as_round_rect(float_window, scale_factor)?;
        let mouse_app = app.clone();
        let scheduler = CaptureScheduler::start(mouse_app.clone())?;
        mouse_hook::start_mouse_hook(float_window, move |event| {
            if screenshot::is_active() { return; }
            let generation = {
                let controller = mouse_app.state::<Mutex<SelectionController>>();
                let mut controller = controller
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if event.selection_gesture && !event.clicked_float {
                    controller.begin_selection_capture()
                } else {
                    controller.begin_mouse_up()
                }
            };
            if event.clicked_float {
                return;
            }
            if selection_gesture_hits_app_window(&mouse_app, &event) {
                dispatch_mouse_up(&mouse_app, generation, CaptureOutcome::Empty, false);
                return;
            }
            if !is_auto_selection_enabled(&mouse_app) {
                dispatch_mouse_up(&mouse_app, generation, CaptureOutcome::Empty, false);
                return;
            }
            if !event.selection_gesture {
                dispatch_mouse_up(&mouse_app, generation, CaptureOutcome::Empty, false);
                return;
            }
            let Some(start_point) = event.start_point else {
                dispatch_mouse_up(&mouse_app, generation, CaptureOutcome::Empty, false);
                return;
            };
            if let Err(error) = hide_float(&mouse_app) {
                eprintln!("Previous selection float hide failed before capture: {error}");
            }
            scheduler.submit(CaptureRequest {
                generation,
                point: event.point,
                start_point,
            });
        })
        .map_err(|error| error.to_string())
    })();

    if let Err(error) = result {
        if let Err(close_error) = window.destroy() {
            eprintln!("Partially initialized selection float could not be closed: {close_error}");
        }
        return Err(error);
    }
    Ok(())
}

pub fn run() {
    logging::install_panic_hook();
    let _instance = match single_instance::acquire() {
        Ok(Some(guard)) => guard,
        Ok(None) => return,
        Err(error) => {
            logging::error(&error);
            logging::show_fatal_error_dialog(&error);
            return;
        }
    };
    let (preferences, preferences_load_failed) = match load_preferences_sync() {
        Ok(preferences) => (preferences, false),
        Err(error) => {
            logging::error(format!("Could not load interface preferences, using defaults: {error}"));
            (UserPreferences::default(), true)
        }
    };
    let run_result = tauri::Builder::default()
        .plugin(tauri::plugin::Builder::<_, ()>::new("native-input-preferences")
            .on_webview_ready(|webview| {
                if let Err(error) = webview.with_webview(|platform| {
                    use windows::core::Interface;
                    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings4;
                    let result = unsafe { (|| -> windows::core::Result<()> {
                        let settings: ICoreWebView2Settings4 = platform.controller().CoreWebView2()?.Settings()?.cast()?;
                        settings.SetIsGeneralAutofillEnabled(false)?;
                        settings.SetIsPasswordAutosaveEnabled(false)?;
                        Ok(())
                    })() };
                    if let Err(error) = result { eprintln!("Disable WebView autofill failed: {error}"); }
                }) { eprintln!("Configure WebView input preferences failed: {error}"); }
            }).build())
        .manage(Mutex::<SelectionController>::default())
        .manage(Mutex::new(preferences))
        .manage(Mutex::new(None::<TranslationBatch>))
        .manage(EnabledProvidersUpdateLock(Mutex::new(())))
        .manage(PreferencesUpdateLock(Mutex::new(())))
        .manage(PreferencesLoadFailure(preferences_load_failed))
        .manage(Mutex::<TranslationWindowState>::default())
        .manage(Mutex::<AddProviderWindowState>::default())
        .manage(Mutex::<SettingsWindowState>::default())
        .manage(translation_runtime::TranslationRuntime::default())
        .on_window_event(handle_resident_window_event)
        .setup(move |app| {
            {
                let window = ensure_translation_window(app.handle())?;
                let appearance = current_window_appearance(app.handle());
                configure_standard_window_frame(
                    &window,
                    appearance.dark,
                    appearance.follow_system,
                )?;
            }
            initialize_tray_icon(
                app,
                is_auto_selection_enabled(app.handle()),
                trigger_screenshot,
                toggle_auto_selection,
                spawn_settings_window,
                open_quick_translate_from_tray,
            )?;
            let initial = current_preferences(app.handle());
            match shortcuts::Shortcuts::start(app.handle().clone(), &initial.selection_shortcut, &initial.screenshot_shortcut, &initial.quick_translate_shortcut) {
                Ok(service) => { app.manage(service); }
                Err(error) => eprintln!("Shortcut initialization failed: {error}"),
            }
            if is_auto_selection_enabled(app.handle()) {
                if let Err(error) = initialize_selection_float(app.handle()) {
                    eprintln!("Selection float disabled: {error}");
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            shortcuts::get_shortcut_error,
            shortcuts::set_shortcut_recording,
            autostart::get_autostart,
            autostart::set_autostart,
            translate_text,
            change_translation_target,
            retranslate_model,
            get_latest_translation,
            translate_selection_float,
            selection_float_ready,
            finish_selection_float_hide,
            screenshot_translate,
            enhanced_ocr::get_ocr_status,
            wechat_ocr::set_wechat_ocr_path,
            wechat_ocr::choose_wechat_ocr_path,
            enhanced_ocr::open_rapidocr_download,
            enhanced_ocr::import_enhanced_ocr,
            save_provider_config,
            create_custom_provider,
            get_custom_providers,
            get_provider_config,
            get_provider_summaries,
            delete_custom_provider,
            test_provider_connection,
            fetch_provider_models,
            get_enabled_providers,
            set_provider_enabled,
            get_preferences,
            test_proxy_connection,
            set_user_preference,
            hide_window,
            translation_window_ready,
            fit_translation_window_height,
            minimize_window,
            toggle_maximize_window,
            is_window_maximized,
            set_window_appearance,
            open_settings_window,
            settings_window_ready,
            open_add_provider_window,
            add_provider_window_ready,
            return_to_settings_window,
            hide_settings_window,
        ])
        .run(tauri::generate_context!());
    if let Err(error) = run_result {
        let message = format!("启动 Duuink 失败：{error}");
        logging::error(&message);
        logging::show_fatal_error_dialog(&message);
    }
}
