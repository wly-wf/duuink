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
    window_layout::fit_resizable_window,
};
use ocr::{enhanced as enhanced_ocr, screenshot, wechat as wechat_ocr};
use selection::{
    mouse_hook,
    state::{self as selection_state, Anchor, SelectionController, StateChange},
    windows::{self as windows_selection, capture_selection, CaptureOutcome},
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
    image::Image as TauriImage,
    menu::{CheckMenuItemBuilder, Menu, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    window::Color,
    webview::PageLoadEvent,
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Position, Size, Theme, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

pub(crate) const CREATE_NO_WINDOW: u32 = 0x08000000;
const THINKING_DISABLED: &str = "disabled";
const FLOAT_BUTTON_SIZE: i32 = 28;
const FLOAT_SIZE: i32 = FLOAT_BUTTON_SIZE + 4;
pub(crate) const FLOAT_PADDING: i32 = (FLOAT_SIZE - FLOAT_BUTTON_SIZE) / 2;
const FLOAT_ANCHOR_GAP: i32 = 10;
const FLOAT_ANCHOR_VERTICAL_GAP: i32 = 18;
const TRANSLATION_WINDOW_WIDTH: f64 = 460.0;
const TRANSLATION_WINDOW_HEIGHT: f64 = 480.0;
const TRANSLATION_WINDOW_MIN_WIDTH: f64 = 360.0;
const TRANSLATION_WINDOW_MIN_HEIGHT: f64 = 300.0;
const SETTINGS_WINDOW_WIDTH: f64 = 960.0;
const SETTINGS_WINDOW_HEIGHT: f64 = 680.0;
const SETTINGS_WINDOW_MIN_WIDTH: f64 = 640.0;
const SETTINGS_WINDOW_MIN_HEIGHT: f64 = 480.0;
const ADD_PROVIDER_WINDOW_WIDTH: f64 = 560.0;
const ADD_PROVIDER_WINDOW_HEIGHT: f64 = 560.0;
const ADD_PROVIDER_WINDOW_MIN_WIDTH: f64 = 460.0;
const ADD_PROVIDER_WINDOW_MIN_HEIGHT: f64 = 460.0;
pub(crate) const FLOAT_CORNER_RADIUS: i32 = 14;

static NEXT_TRANSLATION_REQUEST_ID: AtomicU64 = AtomicU64::new(0);
// 0 = unknown, 1 = normal, 2 = maximized. Kept lock-free so synchronous
// WindowEvent::Resized callbacks during window creation/reveal can never
// re-enter Mutex<SettingsWindowState>.
static SETTINGS_LAST_MAXIMIZED: AtomicU8 = AtomicU8::new(0);

pub(crate) fn wide_null(value: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.as_ref().encode_wide().chain(Some(0)).collect()
}

fn physical_float_metric(logical_pixels: i32, scale_factor: f64) -> i32 {
    (f64::from(logical_pixels) * scale_factor).round().max(1.0) as i32
}

fn shape_float_window_as_round_rect(
    hwnd: windows::Win32::Foundation::HWND,
    scale_factor: f64,
) -> Result<(), String> {
    use windows::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, HGDIOBJ, SetWindowRgn},
        UI::WindowsAndMessaging::{
            GetClientRect, GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_STYLE,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
            WINDOW_STYLE, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU,
            WS_THICKFRAME,
        },
    };

    // Tauri already requests an undecorated window, but some Windows/WebView2
    // combinations restore the normal non-client frame when this tiny window
    // is shown. Strip it again at the native handle so the only visible and
    // clickable surface is the icon's rounded-rectangle region.
    let mut style = WINDOW_STYLE(unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32);
    style &= !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX);
    unsafe { SetWindowLongW(hwnd, GWL_STYLE, style.0 as i32) };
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
            physical_float_metric(FLOAT_SIZE, scale_factor),
            physical_float_metric(FLOAT_SIZE, scale_factor),
        )
    };
    if region.is_invalid() {
        return Err("Could not create the rounded selection-float region.".into());
    }

    if unsafe { SetWindowRgn(hwnd, Some(region), true) } == 0 {
        let _ = unsafe { DeleteObject(HGDIOBJ(region.0)) };
        return Err("Could not apply the rounded selection-float region.".into());
    }

    Ok(())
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
}

impl TranslationBatch {
    fn begin_model_refresh(&mut self, provider: &str, model: &str, language: Option<TargetLanguage>) -> Result<u64, String> {
        let target = self.results.iter_mut().find(|result| result.provider_id == provider && result.model == model)
            .ok_or("未找到要重新翻译的模型。")?;
        if language.is_none() && target.translation.is_none() && target.error.is_none() {
            return Err("该模型正在翻译，请稍候。".into());
        }
        target.revision += 1;
        if let Some(language) = language { target.target_language = language; }
        target.translation = None;
        target.error = None;
        Ok(target.revision)
    }

    fn apply_model_result(&mut self, incoming: &ProviderTranslation) -> bool {
        let Some(target) = self.results.iter_mut().find(|result| {
            result.provider_id == incoming.provider_id && result.model == incoming.model
                && result.revision == incoming.revision
        }) else { return false; };
        *target = incoming.clone();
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

fn clamp_float_position(
    anchor: Anchor,
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
) -> Anchor {
    let max_x = (work_x + work_width as i32 - FLOAT_SIZE).max(work_x);
    let max_y = (work_y + work_height as i32 - FLOAT_SIZE).max(work_y);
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

const TRANSLATION_WINDOW_GAP: i32 = 12;

#[derive(Clone, Copy, Debug)]
struct FloatPlacement {
    x: i32,
    y: i32,
    width: u32,
    scale_factor: f64,
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
}

fn translation_window_position(placement: FloatPlacement, window_width: u32, window_height: u32) -> Anchor {
    let work_right = placement.work_x + placement.work_width as i32;
    let max_x = (work_right - window_width as i32).max(placement.work_x);
    let max_y = (placement.work_y + placement.work_height as i32 - window_height as i32)
        .max(placement.work_y);
    let right_x = placement.x
        .saturating_add(placement.width as i32)
        .saturating_add(TRANSLATION_WINDOW_GAP);
    let left_x = placement.x
        .saturating_sub(window_width as i32)
        .saturating_sub(TRANSLATION_WINDOW_GAP);
    let x = if right_x.saturating_add(window_width as i32) <= work_right {
        right_x
    } else {
        left_x
    };

    Anchor {
        x: x.clamp(placement.work_x, max_x),
        y: placement.y.clamp(placement.work_y, max_y),
    }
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

fn monitor_for_anchor(window: &WebviewWindow, anchor: &Anchor) -> Result<tauri::Monitor, String> {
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

    window.current_monitor().map_err(|error| error.to_string())?
        .or_else(|| monitors.into_iter().next())
        .ok_or_else(|| "No monitor is available for the selection float.".to_string())
}

fn show_float(app: &AppHandle, anchor: Anchor, generation: u64) -> Result<(), String> {
    let window = app.get_webview_window("selection-float")
        .ok_or_else(|| "Selection float window is unavailable.".to_string())?;
    let monitor = monitor_for_anchor(&window, &anchor)?;
    let work_area = monitor.work_area();
    let position = clamp_float_position(
        anchor,
        work_area.position.x,
        work_area.position.y,
        work_area.size.width,
        work_area.size.height,
    );

    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd,
            None,
            position.x,
            position.y,
            0,
            0,
            windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
        )
    }
    .map_err(|error| error.to_string())?;
    window.show().map_err(|error| error.to_string())?;
    window.emit("selection-float:show", serde_json::json!({ "generation": generation }))
        .map_err(|error| error.to_string())
}

fn hide_float(app: &AppHandle) -> Result<(), String> {
    let window = app.get_webview_window("selection-float")
        .ok_or_else(|| "Selection float window is unavailable.".to_string())?;
    window.hide().map_err(|error| error.to_string())?;
    window.emit("selection-float:hide", ()).map_err(|error| error.to_string())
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
    if matches!(event, tauri::WindowEvent::Resized(_)) && window.label() == "settings" {
        if let Ok(maximized) = window.is_maximized() {
            let encoded = if maximized { 2 } else { 1 };
            if SETTINGS_LAST_MAXIMIZED.swap(encoded, Ordering::AcqRel) != encoded {
                let _ = window.emit_to(window.label(), "window-maximized-changed", maximized);
            }
        }
    }
    if matches!(window.label(), "main" | "selection-float") {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            // These windows back the tray and mouse hook throughout the session.
            // Alt+F4 and native close requests should only dismiss their surface.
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

fn capture_float_placement(app: &AppHandle) -> Result<FloatPlacement, String> {
    let window = app.get_webview_window("selection-float")
        .ok_or_else(|| "Selection float window is unavailable.".to_string())?;
    let position = window.outer_position().map_err(|error| error.to_string())?;
    let size = window.outer_size().map_err(|error| error.to_string())?;
    let scale_factor = window.scale_factor().map_err(|error| error.to_string())?;
    let monitor = monitor_for_anchor(&window, &Anchor { x: position.x, y: position.y })?;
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

/// Computes the translation window position from the float placement and
/// applies it. The size used for the left/right decision is derived from the
/// locked logical window size and the float monitor's scale factor, so a
/// stale or hidden window state cannot skew the result.
fn position_translation_window(window: &WebviewWindow, placement: FloatPlacement) -> Result<(), String> {
    let current = window.outer_size().ok().filter(|size| size.width > 0 && size.height > 0);
    let width = current
        .map(|size| size.width)
        .unwrap_or_else(|| (TRANSLATION_WINDOW_WIDTH * placement.scale_factor).round().max(1.0) as u32);
    let height = current
        .map(|size| size.height)
        .unwrap_or_else(|| (TRANSLATION_WINDOW_HEIGHT * placement.scale_factor).round().max(1.0) as u32);
    let position = translation_window_position(placement, width, height);
    window.set_position(Position::Physical(PhysicalPosition::new(position.x, position.y)))
        .map_err(|error| error.to_string())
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
                            errors.push(ProviderTranslation { target_language, revision: 0, provider_id: provider, model: model.clone(), translation: None, error: Some("所选模型未配置，请重新选择。".into()) });
                            continue;
                        }
                        None => config.models.clone(),
                    };
                    targets.extend(models.into_iter().map(|model| (provider.clone(), model, config.clone())));
                }
                Err(error) => {
                    errors.push(ProviderTranslation { target_language, revision: 0, provider_id: provider,
                        model: requested_model.clone().unwrap_or_default(), translation: None, error: Some(error) });
                }
            }
        }
        (targets, errors)
    }).await.map_err(|error| error.to_string())?;
    initial_results.extend(targets.iter().map(|(provider, model, _)| ProviderTranslation {
        target_language,
        revision: 0,
        provider_id: provider.clone(), model: model.clone(), translation: None, error: None,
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
    if let Some(placement) = float_placement {
        position_translation_window(&window, placement)?;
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
    // deterministic.
    if let Some(placement) = float_placement {
        position_translation_window(&window, placement)?;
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
            let result = match request_translation_with_config(
                task_provider, task_model, request_text, task_preferences, config, target_language,
            ).await {
                Ok(result) => result,
                Err(error) => ProviderTranslation {
                    target_language,
                    revision: 0,
                    provider_id: provider, model, translation: None, error: Some(error),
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
                let result = ProviderTranslation { target_language, revision: 0, provider_id: provider, model, translation: None, error: Some(error) };
                publish_provider_result(&app, request_id, &result);
            },
            Err(error) if error.is_cancelled() => {
                // A direction change supersedes only this model; the rest of the batch continues.
                if !get_latest_translation(app.clone()).is_some_and(|batch| batch.request_id == request_id) {
                    return Err("翻译已被更新的请求替代。".into());
                }
            },
            Err(error) => {
                let result = ProviderTranslation { target_language, revision: 0, provider_id: provider, model, translation: None, error: Some(format!("翻译任务失败：{error}")) };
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
    let task = tokio::spawn(async move {
        let _permit = permits.acquire_owned().await.map_err(|error| error.to_string())?;
        let mut result = request_translation_with_config(provider.clone(), model.clone(), source, preferences, config, target_language).await
            .unwrap_or_else(|error| ProviderTranslation { target_language, revision: 0, provider_id: provider, model, translation: None, error: Some(error) });
        result.revision = revision;
        Ok::<_, String>(result)
    });
    app.state::<translation_runtime::TranslationRuntime>().track(request_id, &identity.0, &identity.1, revision, task.abort_handle());
    let translated = match task.await {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => ProviderTranslation {
            target_language,
            revision, provider_id: identity.0, model: identity.1, translation: None, error: Some(error),
        },
        Err(error) if error.is_cancelled() => return Err("翻译已被更新的请求替代。".into()),
        Err(error) => ProviderTranslation {
            target_language,
            revision, provider_id: identity.0, model: identity.1, translation: None,
            error: Some(format!("翻译任务失败：{error}")),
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
            if let Err(error) = refresh_tray_auto_selection(&callback_app) {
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
    if let Err(error) = hide_float(&app) {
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
                if let Err(show_error) = show_float(&app, selection.anchor, selection.generation) {
                    eprintln!("Selection float restore failed after translation error: {show_error}");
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
    let _ = hide_float(&app);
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

fn build_tray_menu(app: &AppHandle) -> Result<Menu<tauri::Wry>, String> {
    let screenshot_item = MenuItemBuilder::with_id("screenshot-translate", "截图翻译")
        .build(app).map_err(|error| error.to_string())?;
    let auto_selection_item = CheckMenuItemBuilder::with_id("toggle-auto-selection", "划词翻译")
        .checked(is_auto_selection_enabled(app))
        .build(app)
        .map_err(|error| error.to_string())?;
    let settings_item = MenuItemBuilder::with_id("settings", "设置")
        .build(app)
        .map_err(|error| error.to_string())?;
    let quit_item = MenuItemBuilder::with_id("quit", "退出")
        .build(app)
        .map_err(|error| error.to_string())?;
    Menu::with_items(app, &[&screenshot_item, &auto_selection_item, &settings_item, &quit_item])
        .map_err(|error| error.to_string())
}

fn refresh_tray_auto_selection(app: &AppHandle) -> Result<(), String> {
    let tray = app
        .tray_by_id("duuink-tray")
        .ok_or_else(|| "Tray icon is unavailable.".to_string())?;
    let menu = build_tray_menu(app)?;
    tray.set_menu(Some(menu)).map_err(|error| error.to_string())
}

fn toggle_auto_selection(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = set_user_preference(app, "toggleAutoSelection".into(), serde_json::Value::Null).await {
            eprintln!("Auto selection preference save failed: {error}");
        }
    });
}

fn is_tray_primary_activation(button: MouseButton, button_state: MouseButtonState) -> bool {
    button == MouseButton::Left && button_state == MouseButtonState::Down
}

#[cfg(target_os = "windows")]
fn windows_taskbar_uses_light_theme() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    let subkey = wide_null("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value_name = wide_null("SystemUsesLightTheme");
    let mut value: u32 = 0;
    let mut value_size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey.as_ptr()),
            windows::core::PCWSTR(value_name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut value).cast()),
            Some(&mut value_size),
        )
    };
    status.is_ok() && value != 0
}

#[cfg(not(target_os = "windows"))]
fn windows_taskbar_uses_light_theme() -> bool {
    false
}

fn tray_icon_image_for_taskbar(light_taskbar: bool) -> Result<TauriImage<'static>, String> {
    let bytes: &[u8] = if light_taskbar {
        include_bytes!("../icons/tray-icon-light.png")
    } else {
        include_bytes!("../icons/tray-icon-dark.png")
    };
    TauriImage::from_bytes(bytes)
        .map_err(|error| format!("Could not load the tray icon asset: {error}"))
}

fn sync_tray_icon_theme(app: &AppHandle) {
    let Some(tray) = app.tray_by_id("duuink-tray") else {
        return;
    };
    match tray_icon_image_for_taskbar(windows_taskbar_uses_light_theme()) {
        Ok(icon) => {
            if let Err(error) = tray.set_icon(Some(icon)) {
                eprintln!("Could not refresh tray icon for system theme: {error}");
            }
        }
        Err(error) => eprintln!("{error}"),
    }
}

fn initialize_tray_icon(app: &tauri::App) -> Result<(), String> {
    let icon = tray_icon_image_for_taskbar(windows_taskbar_uses_light_theme())?;
    let menu = build_tray_menu(app.handle())?;

    TrayIconBuilder::with_id("duuink-tray")
        .icon(icon)
        .tooltip("Duuink")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            match event.id().as_ref() {
                "screenshot-translate" => trigger_screenshot(app.clone()),
                "toggle-auto-selection" => toggle_auto_selection(app),
                "settings" => spawn_settings_window(app),
                "quit" => app.exit(0),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button,
                button_state,
                ..
            } = event
            {
                if is_tray_primary_activation(button, button_state) {
                    show_translation_window(tray.app_handle(), true);
                }
            }
        })
        .build(app)
        .map_err(|error| error.to_string())?;

    Ok(())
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
            initialize_tray_icon(app)?;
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
