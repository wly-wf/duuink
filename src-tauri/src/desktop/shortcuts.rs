use std::sync::{mpsc, Mutex, atomic::{AtomicBool, Ordering}};
use tauri::{Emitter, Manager};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT},
        WindowsAndMessaging::{GetForegroundWindow, GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY}},
};

pub fn default_shortcut() -> String { "Alt+T".into() }
pub fn default_screenshot_shortcut() -> String { "Alt+O".into() }
pub fn default_quick_translate_shortcut() -> String { "Alt+Q".into() }

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action { Selection, Screenshot, QuickTranslate }
impl Action { fn index(self) -> usize { match self { Self::Selection => 0, Self::Screenshot => 1, Self::QuickTranslate => 2 } } }
static RECORDING: AtomicBool = AtomicBool::new(false);

fn deserialize_or<'de, D: serde::Deserializer<'de>>(deserializer: D, fallback: fn() -> String) -> Result<String, D::Error> {
    let value = <String as serde::Deserialize>::deserialize(deserializer)?;
    Ok(parse(&value).map(|s| s.name).unwrap_or_else(|_| fallback()))
}
pub fn deserialize_shortcut<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    deserialize_or(deserializer, default_shortcut)
}
pub fn deserialize_screenshot_shortcut<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    deserialize_or(deserializer, default_screenshot_shortcut)
}
pub fn deserialize_quick_translate_shortcut<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    deserialize_or(deserializer, default_quick_translate_shortcut)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Shortcut { pub name: String, modifiers: u32, key: u32 }

pub fn parse(value: &str) -> Result<Shortcut, String> {
    let parts: Vec<_> = value.split('+').collect();
    let mut modifiers = 0;
    for part in &parts[..parts.len().saturating_sub(1)] {
        let flag = match *part { "Ctrl" => 2, "Alt" => 1, "Shift" => 4, _ => return Err("请使用 Ctrl、Alt 或 Shift 加字母、数字或功能键。".into()) };
        if modifiers & flag != 0 { return Err("快捷键不能包含重复按键。".into()); }
        modifiers |= flag;
    }
    let key_name = *parts.last().unwrap_or(&"");
    let key = if key_name.len() == 1 && key_name.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
        u32::from(key_name.as_bytes()[0])
    } else if let Some(number) = key_name.strip_prefix('F').and_then(|s| s.parse::<u32>().ok()).filter(|n| (1..=24).contains(n) && *n != 12) {
        0x70 + number - 1
    } else { return Err("请使用字母、数字或 F1–F24（F12 除外）。".into()); };
    if modifiers & 3 == 0 { return Err("快捷键需要包含 Ctrl 或 Alt。".into()); }
    let mut canonical = Vec::new();
    for (flag, label) in [(2, "Ctrl"), (1, "Alt"), (4, "Shift")] { if modifiers & flag != 0 { canonical.push(label); } }
    canonical.push(key_name);
    Ok(Shortcut { name: canonical.join("+"), modifiers, key })
}

struct Registration { id: i32, active: Option<Shortcut> }
type Request = (Action, Shortcut, mpsc::Sender<Result<(), String>>);
pub struct Shortcuts {
    thread_id: u32,
    sender: mpsc::Sender<Request>,
    errors: Mutex<[Option<String>; 3]>,
}

impl Shortcuts {
    pub fn start(app: tauri::AppHandle, selection: &str, screenshot: &str, quick_translate: &str) -> Result<Self, String> {
        let initial = [parse(selection)?, parse(screenshot)?, parse(quick_translate)?];
        let (sender, receiver) = mpsc::channel::<Request>();
        let (ready, startup) = mpsc::sync_channel(1);
        std::thread::Builder::new().name("translation-shortcuts".into()).spawn(move || {
            let mut message = MSG::default();
            unsafe { let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE); }
            let mut registrations = [Registration { id: 2, active: None }, Registration { id: 4, active: None }, Registration { id: 6, active: None }];
            let [selection, screenshot, quick_translate] = initial;
            let errors = [
                replace_action(&mut registrations, Action::Selection, selection, register, |_| {}).err(),
                replace_action(&mut registrations, Action::Screenshot, screenshot, register, |_| {}).err(),
                replace_action(&mut registrations, Action::QuickTranslate, quick_translate, register, |_| {}).err(),
            ];
            let _ = ready.send((unsafe { GetCurrentThreadId() }, errors));
            while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
                if message.message == WM_APP {
                    while let Ok((action, candidate, response)) = receiver.try_recv() {
                        let result = replace_action(&mut registrations, action, candidate, register,
                            |old_id| { let _ = unsafe { UnregisterHotKey(None, old_id) }; });
                        let _ = response.send(result);
                    }
                } else if message.message == WM_HOTKEY {
                    for (index, registration) in registrations.iter().enumerate() {
                        if message.wParam.0 != registration.id as usize { continue; }
                        if let Some(shortcut) = registration.active.as_ref() {
                            let settings_focused = app.get_webview_window("settings").and_then(|window| window.hwnd().ok())
                                .is_some_and(|hwnd| hwnd.0 == unsafe { GetForegroundWindow() }.0);
                            if RECORDING.load(Ordering::Relaxed) && settings_focused {
                                let _ = app.emit_to("settings", "shortcut-recorded", &shortcut.name);
                            } else if index == Action::Selection.index() {
                                crate::trigger_selection_shortcut(app.clone(), shortcut.name.clone());
                            } else if index == Action::Screenshot.index() && !crate::ocr::screenshot::is_active() {
                                crate::trigger_screenshot(app.clone());
                            } else if index == Action::QuickTranslate.index() {
                                crate::show_translation_window(&app, true);
                            }
                        }
                    }
                }
            }
            for registration in registrations {
                if registration.active.is_some() { let _ = unsafe { UnregisterHotKey(None, registration.id) }; }
            }
        }).map_err(|e| e.to_string())?;
        let (thread_id, errors) = startup.recv().map_err(|e| e.to_string())?;
        Ok(Self { thread_id, sender, errors: Mutex::new(errors) })
    }

    pub fn set(&self, action: Action, value: &str) -> Result<(), String> {
        let (response, result) = mpsc::channel();
        self.sender.send((action, parse(value)?, response)).map_err(|_| "快捷键服务不可用，请重启软件。")?;
        unsafe { PostThreadMessageW(self.thread_id, WM_APP, WPARAM(0), LPARAM(0)) }.map_err(|e| e.to_string())?;
        result.recv().map_err(|_| "快捷键服务不可用，请重启软件。")??;
        self.errors.lock().unwrap_or_else(|e| e.into_inner())[action.index()] = None;
        Ok(())
    }
}

fn replace_action(registrations: &mut [Registration; 3], action: Action, candidate: Shortcut,
    register: impl FnOnce(i32, &Shortcut) -> Result<(), String>, unregister: impl FnOnce(i32)) -> Result<(), String> {
    if registrations.iter().enumerate().any(|(index, registration)| index != action.index() && registration.active.as_ref() == Some(&candidate)) {
        return Err("不同翻译功能不能使用相同的快捷键。".into());
    }
    let registration = &mut registrations[action.index()];
    replace_registration(&mut registration.active, &mut registration.id, candidate, register, unregister)
}

fn register(id: i32, shortcut: &Shortcut) -> Result<(), String> {
    unsafe { RegisterHotKey(None, id, HOT_KEY_MODIFIERS(shortcut.modifiers) | MOD_NOREPEAT, shortcut.key) }
        .map_err(|_| format!("{} 注册失败，可能已被其他程序占用，请选择其他快捷键。", shortcut.name))
}

fn replace_registration(
    active: &mut Option<Shortcut>, id: &mut i32, candidate: Shortcut,
    register: impl FnOnce(i32, &Shortcut) -> Result<(), String>, unregister: impl FnOnce(i32),
) -> Result<(), String> {
    if active.as_ref() == Some(&candidate) { return Ok(()); }
    let next_id = if *id % 2 == 1 { *id + 1 } else { *id - 1 };
    // Keep the previous registration until the new combination is secured.
    register(next_id, &candidate)?;
    if active.is_some() { unregister(*id); }
    *id = next_id;
    *active = Some(candidate);
    Ok(())
}

#[tauri::command]
pub fn get_shortcut_error(app: tauri::AppHandle, action: Option<Action>) -> Option<String> {
    app.try_state::<Shortcuts>().map(|s| s.errors.lock().unwrap_or_else(|e| e.into_inner())[action.unwrap_or(Action::Selection).index()].clone())
        .unwrap_or(Some("快捷键服务不可用，请重启软件。".into()))
}

#[tauri::command]
pub fn set_shortcut_recording(window: tauri::WebviewWindow, recording: bool) -> Result<(), String> {
    if window.label() != "settings" { return Err("只能在设置窗口录制快捷键。".into()); }
    RECORDING.store(recording, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_shortcuts_and_rejects_unsafe_or_incomplete_combinations() {
        assert_eq!(parse("Shift+Alt+Ctrl+T").unwrap().name, "Ctrl+Alt+Shift+T");
        assert_eq!(parse(&default_shortcut()).unwrap().key, 0x54);
        assert_eq!(parse("Ctrl+F24").unwrap().key, 0x87);
        for value in ["", "T", "Shift+T", "Alt", "Alt+Alt+T", "Win+T", "Alt+F12", "Alt+F25", "Alt+é"] { assert!(parse(value).is_err(), "{value}"); }
    }
    #[test]
    fn conflicting_shortcut_preserves_previous_registration_and_success_replaces_it() {
        let mut active = Some(parse("Alt+T").unwrap());
        let mut id = 1;
        let events = std::cell::RefCell::new(Vec::new());
        assert!(replace_registration(&mut active, &mut id, parse("Ctrl+Q").unwrap(),
            |_, _| Err("occupied".into()), |_| panic!("must retain the old registration")).is_err());
        assert_eq!(active.as_ref().unwrap().name, "Alt+T");
        assert_eq!(id, 1);
        replace_registration(&mut active, &mut id, parse("Ctrl+Q").unwrap(),
            |id, _| { events.borrow_mut().push(("register", id)); Ok(()) },
            |id| events.borrow_mut().push(("unregister", id))).unwrap();
        assert_eq!(*events.borrow(), [("register", 2), ("unregister", 1)]);
        assert_eq!(active.as_ref().unwrap().name, "Ctrl+Q");
        replace_registration(&mut active, &mut id, parse("Ctrl+Q").unwrap(),
            |_, _| panic!("unchanged shortcut must not be registered twice"), |_| panic!()).unwrap();
    }

    #[test]
    fn screenshot_registration_uses_independent_ids_and_preserves_selection_on_conflict() {
        let mut registrations = [Registration { id: 1, active: Some(parse("Alt+T").unwrap()) },
            Registration { id: 3, active: Some(parse(&default_screenshot_shortcut()).unwrap()) },
            Registration { id: 5, active: Some(parse(&default_quick_translate_shortcut()).unwrap()) }];
        assert_eq!(parse(&default_screenshot_shortcut()).unwrap().key, 0x4f);
        assert!(replace_action(&mut registrations, Action::Screenshot, parse("Alt+T").unwrap(),
            |_, _| panic!("must reject the other action's shortcut"), |_| panic!("must retain both registrations")).is_err());
        assert!(replace_action(&mut registrations, Action::Screenshot, parse("Ctrl+S").unwrap(),
            |_, _| Err("occupied".into()), |_| panic!("must retain the screenshot registration")).is_err());
        assert_eq!(registrations[0].active.as_ref().unwrap().name, "Alt+T");
        assert_eq!(registrations[1].active.as_ref().unwrap().name, "Alt+O");
        let events = std::cell::RefCell::new(Vec::new());
        replace_action(&mut registrations, Action::Screenshot, parse("Ctrl+S").unwrap(),
            |id, _| { events.borrow_mut().push(("register", id)); Ok(()) },
            |id| events.borrow_mut().push(("unregister", id))).unwrap();
        assert_eq!(*events.borrow(), [("register", 4), ("unregister", 3)]);
        assert_eq!(registrations[0].id, 1);
        replace_action(&mut registrations, Action::Screenshot, parse("Alt+O").unwrap(),
            |id, _| { assert_eq!(id, 3); Ok(()) }, |id| assert_eq!(id, 4)).unwrap();
        assert_eq!(registrations[0].active.as_ref().unwrap().name, "Alt+T");
    }

    #[test]
    fn a_failed_selection_startup_does_not_prevent_screenshot_registration() {
        let mut registrations = [Registration { id: 2, active: None }, Registration { id: 4, active: None }, Registration { id: 6, active: None }];
        assert!(replace_action(&mut registrations, Action::Selection, parse("Alt+T").unwrap(),
            |_, _| Err("occupied".into()), |_| panic!("no previous registration")).is_err());
        replace_action(&mut registrations, Action::Screenshot, parse("Alt+O").unwrap(),
            |id, _| { assert_eq!(id, 3); Ok(()) }, |_| panic!("no previous registration")).unwrap();
        assert!(registrations[0].active.is_none());
        assert_eq!(registrations[1].active.as_ref().unwrap().name, "Alt+O");
    }

    #[test]
    fn quick_translate_registration_is_independent_and_rejects_both_other_shortcuts() {
        let mut registrations = [Registration { id: 1, active: Some(parse("Alt+T").unwrap()) },
            Registration { id: 3, active: Some(parse("Alt+O").unwrap()) }, Registration { id: 6, active: None }];
        for value in ["Alt+T", "Alt+O"] {
            assert!(replace_action(&mut registrations, Action::QuickTranslate, parse(value).unwrap(),
                |_, _| panic!("must reject conflicting shortcuts"), |_| panic!("must retain registrations")).is_err());
        }
        replace_action(&mut registrations, Action::QuickTranslate, parse(&default_quick_translate_shortcut()).unwrap(),
            |id, _| { assert_eq!(id, 5); Ok(()) }, |_| panic!("no previous registration")).unwrap();
        for action in [Action::Selection, Action::Screenshot] {
            assert!(replace_action(&mut registrations, action, parse("Alt+Q").unwrap(),
                |_, _| panic!("must reject quick translate shortcut"), |_| panic!("must retain registrations")).is_err());
        }
        assert!(replace_action(&mut registrations, Action::QuickTranslate, parse("Ctrl+Q").unwrap(),
            |_, _| Err("occupied".into()), |_| panic!("must retain quick translate registration")).is_err());
        replace_action(&mut registrations, Action::QuickTranslate, parse("Ctrl+Q").unwrap(),
            |id, _| { assert_eq!(id, 6); Ok(()) }, |id| assert_eq!(id, 5)).unwrap();
        assert_eq!(registrations[0].active.as_ref().unwrap().name, "Alt+T");
        assert_eq!(registrations[1].active.as_ref().unwrap().name, "Alt+O");
        assert_eq!(registrations[2].active.as_ref().unwrap().name, "Ctrl+Q");
    }
}
