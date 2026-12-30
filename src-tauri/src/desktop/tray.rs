use std::sync::atomic::{AtomicU8, Ordering};
use tauri::{
    image::Image as TauriImage,
    menu::{CheckMenuItemBuilder, Menu, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle,
};

const TRAY_ID: &str = "duuink-tray";

// 0 = unset, 1 = dark taskbar, 2 = light taskbar.
static LAST_TASKBAR_THEME: AtomicU8 = AtomicU8::new(0);

pub(crate) fn is_tray_primary_activation(
    button: MouseButton,
    button_state: MouseButtonState,
) -> bool {
    button == MouseButton::Left && button_state == MouseButtonState::Down
}

#[cfg(target_os = "windows")]
pub(crate) fn windows_taskbar_uses_light_theme() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    let subkey = crate::wide_null("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value_name = crate::wide_null("SystemUsesLightTheme");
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
pub(crate) fn windows_taskbar_uses_light_theme() -> bool {
    false
}

pub(crate) fn tray_icon_image_for_taskbar(
    light_taskbar: bool,
) -> Result<TauriImage<'static>, String> {
    let bytes: &[u8] = if light_taskbar {
        include_bytes!("../../icons/tray-icon-light.png")
    } else {
        include_bytes!("../../icons/tray-icon-dark.png")
    };
    TauriImage::from_bytes(bytes)
        .map_err(|error| format!("Could not load the tray icon asset: {error}"))
}

pub(crate) fn build_tray_menu(
    app: &AppHandle,
    auto_selection_enabled: bool,
) -> Result<Menu<tauri::Wry>, String> {
    let screenshot_item = MenuItemBuilder::with_id("screenshot-translate", "截图翻译")
        .build(app)
        .map_err(|error| error.to_string())?;
    let auto_selection_item = CheckMenuItemBuilder::with_id("toggle-auto-selection", "划词翻译")
        .checked(auto_selection_enabled)
        .build(app)
        .map_err(|error| error.to_string())?;
    let settings_item = MenuItemBuilder::with_id("settings", "设置")
        .build(app)
        .map_err(|error| error.to_string())?;
    let quit_item = MenuItemBuilder::with_id("quit", "退出")
        .build(app)
        .map_err(|error| error.to_string())?;
    Menu::with_items(
        app,
        &[&screenshot_item, &auto_selection_item, &settings_item, &quit_item],
    )
    .map_err(|error| error.to_string())
}

pub(crate) fn refresh_tray_auto_selection(
    app: &AppHandle,
    auto_selection_enabled: bool,
) -> Result<(), String> {
    let tray = app
        .tray_by_id(TRAY_ID)
        .ok_or_else(|| "Tray icon is unavailable.".to_string())?;
    let menu = build_tray_menu(app, auto_selection_enabled)?;
    tray.set_menu(Some(menu)).map_err(|error| error.to_string())
}

/// Refreshes the Windows notification-area icon when the system taskbar theme
/// changes. Deduplicates bursts of per-window `ThemeChanged` events so PNG
/// decoding and Shell_NotifyIcon updates only run when the theme actually flips.
pub(crate) fn sync_tray_icon_theme(app: &AppHandle) {
    let light_taskbar = windows_taskbar_uses_light_theme();
    let encoded = if light_taskbar { 2 } else { 1 };
    if LAST_TASKBAR_THEME.load(Ordering::Acquire) == encoded {
        return;
    }
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    match tray_icon_image_for_taskbar(light_taskbar) {
        Ok(icon) => {
            if let Err(error) = tray.set_icon(Some(icon)) {
                eprintln!("Could not refresh tray icon for system theme: {error}");
            } else {
                LAST_TASKBAR_THEME.store(encoded, Ordering::Release);
            }
        }
        Err(error) => eprintln!("{error}"),
    }
}

pub(crate) fn initialize_tray_icon(
    app: &tauri::App,
    auto_selection_enabled: bool,
    on_screenshot: fn(AppHandle),
    on_toggle_auto_selection: fn(&AppHandle),
    on_open_settings: fn(&AppHandle),
    on_activate_quick_translate: fn(&AppHandle),
) -> Result<(), String> {
    let light_taskbar = windows_taskbar_uses_light_theme();
    let icon = tray_icon_image_for_taskbar(light_taskbar)?;
    let menu = build_tray_menu(app.handle(), auto_selection_enabled)?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("Duuink")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "screenshot-translate" => on_screenshot(app.clone()),
            "toggle-auto-selection" => on_toggle_auto_selection(app),
            "settings" => on_open_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button,
                button_state,
                ..
            } = event
            {
                if is_tray_primary_activation(button, button_state) {
                    on_activate_quick_translate(tray.app_handle());
                }
            }
        })
        .build(app)
        .map_err(|error| error.to_string())?;

    LAST_TASKBAR_THEME.store(if light_taskbar { 2 } else { 1 }, Ordering::Release);
    Ok(())
}
