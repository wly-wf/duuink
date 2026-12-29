//! Lightweight bounded local file logging, panic capture, and native fatal
//! startup alerts (Release Windows builds hide stderr via windows_subsystem).
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_LOG_BYTES: u64 = 1024 * 1024;
static LOG_LOCK: Mutex<()> = Mutex::new(());

fn log_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| Some(std::env::temp_dir()))?;
    Some(base.join("com.duuink.desktop").join("logs").join("app.log"))
}

fn rotate_if_needed(path: &Path, max_bytes: u64) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.len() < max_bytes {
        return;
    }
    let backup = path.with_extension("log.1");
    let _ = fs::remove_file(&backup);
    let _ = fs::rename(path, &backup);
}

fn append_line(path: &Path, level: &str, message: &str, max_bytes: u64) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    rotate_if_needed(path, max_bytes);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let sanitized = message.replace(['\r', '\n'], " ");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{timestamp}] [{level}] {sanitized}");
    }
}

pub(crate) fn error(message: impl AsRef<str>) {
    let message = message.as_ref();
    eprintln!("{message}");
    if let Some(path) = log_path() {
        append_line(&path, "ERROR", message, MAX_LOG_BYTES);
    }
}

pub(crate) fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("non-string panic payload");
        error(format!("PANIC at {location}: {payload}"));
        previous(info);
    }));
}

pub(crate) fn show_fatal_error_dialog(message: &str) {
    use windows::{
        core::PCWSTR,
        Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
    };
    let title = crate::wide_null("Duuink 启动失败");
    let text = crate::wide_null(message);
    unsafe {
        let _ = MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), MB_OK | MB_ICONERROR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_log_file_when_size_limit_is_reached() {
        let dir = std::env::temp_dir().join(format!(
            "duuink-log-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        let path = dir.join("app.log");
        append_line(&path, "ERROR", "first\nline", 16);
        append_line(&path, "ERROR", "second line", 16);
        let backup = path.with_extension("log.1");
        assert!(backup.is_file(), "expected rotated backup log");
        let rotated = fs::read_to_string(&backup).unwrap();
        assert!(rotated.contains("first line") && !rotated.contains("first\nline"));
        let current = fs::read_to_string(&path).unwrap();
        assert!(current.contains("second line"));
        let _ = fs::remove_dir_all(&dir);
    }
}
