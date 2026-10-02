use std::sync::{mpsc, Mutex};
use tauri::Manager;
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT},
        WindowsAndMessaging::{GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY}},
};

pub fn default_shortcut() -> String { "Alt+T".into() }

pub fn deserialize_shortcut<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let value = <String as serde::Deserialize>::deserialize(deserializer)?;
    Ok(parse(&value).map(|s| s.name).unwrap_or_else(|_| default_shortcut()))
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

type Request = (Shortcut, mpsc::Sender<Result<(), String>>);
pub struct Shortcuts {
    thread_id: u32,
    sender: mpsc::Sender<Request>,
    pub error: Mutex<Option<String>>,
}

impl Shortcuts {
    pub fn start(app: tauri::AppHandle, initial: &str) -> Result<Self, String> {
        let initial = parse(initial)?;
        let (sender, receiver) = mpsc::channel::<Request>();
        let (ready, startup) = mpsc::sync_channel(1);
        std::thread::Builder::new().name("translation-shortcuts".into()).spawn(move || {
            let mut message = MSG::default();
            unsafe { let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE); }
            let mut id = 1;
            let mut active = None;
            let error = register(id, &initial).err();
            if error.is_none() { active = Some(initial); }
            let _ = ready.send((unsafe { GetCurrentThreadId() }, error));
            while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
                if message.message == WM_APP {
                    while let Ok((candidate, response)) = receiver.try_recv() {
                        let result = replace_registration(&mut active, &mut id, candidate, register,
                            |old_id| { let _ = unsafe { UnregisterHotKey(None, old_id) }; });
                        let _ = response.send(result);
                    }
                } else if message.message == WM_HOTKEY && message.wParam.0 == id as usize {
                    if let Some(shortcut) = active.as_ref() {
                        crate::trigger_selection_shortcut(app.clone(), shortcut.name.clone());
                    }
                }
            }
            if active.is_some() { let _ = unsafe { UnregisterHotKey(None, id) }; }
        }).map_err(|e| e.to_string())?;
        let (thread_id, error) = startup.recv().map_err(|e| e.to_string())?;
        Ok(Self { thread_id, sender, error: Mutex::new(error) })
    }

    pub fn set(&self, value: &str) -> Result<(), String> {
        let (response, result) = mpsc::channel();
        self.sender.send((parse(value)?, response)).map_err(|_| "快捷键服务不可用，请重启软件。")?;
        unsafe { PostThreadMessageW(self.thread_id, WM_APP, WPARAM(0), LPARAM(0)) }.map_err(|e| e.to_string())?;
        result.recv().map_err(|_| "快捷键服务不可用，请重启软件。")??;
        *self.error.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(())
    }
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
    let next_id = if *id == 1 { 2 } else { 1 };
    // Keep the previous registration until the new combination is secured.
    register(next_id, &candidate)?;
    if active.is_some() { unregister(*id); }
    *id = next_id;
    *active = Some(candidate);
    Ok(())
}

#[tauri::command]
pub fn get_shortcut_error(app: tauri::AppHandle) -> Option<String> {
    app.try_state::<Shortcuts>().map(|s| s.error.lock().unwrap_or_else(|e| e.into_inner()).clone())
        .unwrap_or(Some("快捷键服务不可用，请重启软件。".into()))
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
}
