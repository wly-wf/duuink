//! Configurable OCR routing and optional RapidOCR component installation.
use std::{fs, io::{BufRead, BufReader, Read, Write}, path::{Path, PathBuf}, process::{Command, Stdio},
    os::windows::process::CommandExt, sync::atomic::{AtomicBool, Ordering}, time::Duration};
use base64::Engine;
use sha2::{Digest, Sha256};
use tauri::{Emitter, Manager};
use crate::screenshot::Image;


const SHA256: &str = "7ad9b283d03436c6cd0296723188699299cb4e5cf9140b410c59543aa5793c40";
const VERSION: &str = "rapidocr-0.2.0-zh-v3";
const FILES: [&str; 5] = ["RapidOCR-json.exe", "models/ch_PP-OCRv3_det_infer.onnx",
    "models/ch_ppocr_mobile_v2.0_cls_infer.onnx", "models/ch_PP-OCRv3_rec_infer.onnx", "models/ppocr_keys_v1.txt"];
const NO_WINDOW: u32 = 0x08000000;
#[derive(Clone, Copy, Debug, Default, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum OcrEngine { #[default] Wechat, Rapidocr }
static INSTALLING: AtomicBool = AtomicBool::new(false);

struct InstallGuard(tauri::AppHandle);
impl InstallGuard {
    fn acquire(app: tauri::AppHandle) -> Result<Self, String> {
        INSTALLING.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self(app)).map_err(|_| "增强 OCR 正在安装，请稍候。".into())
    }
}
impl Drop for InstallGuard { fn drop(&mut self) {
    INSTALLING.store(false, Ordering::Release);
    if let Ok(status) = get_ocr_status(self.0.clone()) { let _ = self.0.emit("ocr-install-status", status); }
} }

fn install_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("ocr").join(VERSION))
}
fn find_engine(root: &Path) -> Option<PathBuf> {
    // Only inspect this fixed package and one wrapper directory.
    for dir in std::iter::once(root.to_path_buf()).chain(fs::read_dir(root).ok()?.flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir() && !kind.is_symlink())).map(|entry| entry.path())) {
        for name in ["RapidOCR-json.exe", "RapidOCR_json.exe"] {
            let exe = dir.join(name);
            if exe.is_file() && FILES[1..].iter().all(|file| dir.join(file).is_file()) { return Some(exe); }
        }
    }
    None
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status { installed: bool, installing: bool, wechat_available: bool, wechat_path: Option<String>, wechat_error: Option<String> }
#[tauri::command]
pub fn get_ocr_status(app: tauri::AppHandle) -> Result<Status, String> {
    let wechat = crate::wechat_ocr::detect();
    Ok(Status { installed: find_engine(&install_root(&app)?).is_some(), installing: INSTALLING.load(Ordering::Acquire),
        wechat_available: wechat.is_some(), wechat_path: wechat.map(|paths| paths.exe.to_string_lossy().into_owned()), wechat_error: crate::wechat_ocr::last_error() })
}

#[tauri::command]
pub fn open_rapidocr_download() -> Result<(), String> {
    use windows::{core::w, Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}};
    let result = unsafe { ShellExecuteW(None, w!("open"), w!("https://github.com/hiroi-sora/RapidOCR-json/releases/tag/v0.2.0"), None, None, SW_SHOWNORMAL) };
    if result.0 as isize <= 32 { return Err("无法打开浏览器，请手动访问 RapidOCR-json 官方发布页。".into()); }
    Ok(())
}
#[tauri::command]
pub async fn import_enhanced_ocr(app: tauri::AppHandle) -> Result<Status, String> {
    let guard = InstallGuard::acquire(app.clone())?;
    let root = install_root(&app)?;
    if find_engine(&root).is_none() {
        let owner = app.get_webview_window("settings").and_then(|window| window.hwnd().ok()).map(|hwnd| hwnd.0 as isize).unwrap_or(0);
        tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
            let Some(path) = pick_package(owner)? else { return Ok(()); };
            let mut bytes = Vec::new();
            fs::File::open(path).map_err(|e| e.to_string())?.take(85_000_001).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            unpack(&bytes, &root)
        }).await.map_err(|e| e.to_string())??;
    }
    drop(guard); get_ocr_status(app)
}

fn pick_package(owner: isize) -> Result<Option<PathBuf>, String> {
    pick_file(owner, "导入官方 RapidOCR-json v0.2.0 压缩包", "RapidOCR 官方压缩包 (*.7z)", "*.7z")
}

pub(crate) fn pick_file(owner: isize, title: &str, filter: &str, pattern: &str) -> Result<Option<PathBuf>, String> {
    use windows::{core::PCWSTR, Win32::{Foundation::HWND, System::Com::*, UI::Shell::{*, Common::COMDLG_FILTERSPEC}}};
    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let (title, filter, pattern) = (wide(title), wide(filter), wide(pattern));
    // File dialogs need an STA. Use a fresh thread, not a reused async worker's COM apartment.
    std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(|e| e.to_string())?;
        struct Apartment;
        impl Drop for Apartment { fn drop(&mut self) { unsafe { CoUninitialize(); } } }
        let _apartment = Apartment;
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        dialog.SetTitle(PCWSTR(title.as_ptr())).map_err(|e| e.to_string())?;
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(filter.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }]).map_err(|e| e.to_string())?;
        dialog.SetOptions(FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR).map_err(|e| e.to_string())?;
        if let Err(error) = dialog.Show(Some(HWND(owner as *mut _))) {
            if error.code().0 == 0x800704c7u32 as i32 { return Ok(None); }
            return Err(error.to_string());
        }
        let path = dialog.GetResult().and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)).map_err(|e| e.to_string())?;
        let result = path.to_string().map(PathBuf::from).map(Some).map_err(|e| e.to_string());
        CoTaskMemFree(Some(path.0.cast())); result
    }).join().map_err(|_| "文件选择窗口异常。".to_string())?
}

fn verify(bytes: &[u8]) -> Result<(), String> {
    if format!("{:x}", Sha256::digest(bytes)) != SHA256 { return Err("OCR 组件校验失败，未安装，请重新下载。".into()); }
    Ok(())
}
fn safe_archive_path(path: &str) -> bool {
    !path.is_empty() && !path.starts_with(['/', '\\']) && !path.contains(':')
        && !path.split(['/', '\\']).any(|part| part == "..")
}
fn unpack(bytes: &[u8], root: &Path) -> Result<(), String> {
    verify(bytes)?;
    let parent = root.parent().ok_or("OCR 安装目录无效。")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let stage = parent.join(format!("install-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    fs::create_dir(&stage).map_err(|e| e.to_string())?;
    struct Cleanup { stage: PathBuf, parent: PathBuf }
    impl Drop for Cleanup {
        fn drop(&mut self) {
            // This guard only removes the newly-created staging directory inside the OCR directory.
            if let (Ok(stage), Ok(parent)) = (self.stage.canonicalize(), self.parent.canonicalize()) {
                if stage != parent && stage.starts_with(&parent) { let _ = fs::remove_dir_all(stage); }
            }
        }
    }
    let _cleanup = Cleanup { stage: stage.clone(), parent: parent.into() };
    let archive = stage.join("component.7z"); fs::write(&archive, bytes).map_err(|e| e.to_string())?;
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("tar.exe");
    let listing = Command::new(&tar).args(["-tf"]).arg(&archive).creation_flags(NO_WINDOW).output().map_err(|_| "无法调用 Windows 解压工具，请更新 Windows。")?;
    if !listing.status.success() || !String::from_utf8_lossy(&listing.stdout).lines().all(safe_archive_path) {
        return Err("OCR 压缩包无法安全解压。".into());
    }
    let output = Command::new(tar).arg("-xf").arg(&archive).arg("-C").arg(&stage)
        .args(FILES.iter().map(|file| format!("RapidOCR-json_v0.2.0/{file}")))
        .creation_flags(NO_WINDOW).output().map_err(|e| e.to_string())?;
    if !output.status.success() || find_engine(&stage).is_none() { return Err("OCR 组件解压失败或文件不完整。".into()); }
    fs::remove_file(&archive).map_err(|e| e.to_string())?;
    commit_install(&stage, root, |from, to| fs::rename(from, to))
}

fn commit_install(stage: &Path, root: &Path, mut rename: impl FnMut(&Path, &Path) -> std::io::Result<()>) -> Result<(), String> {
    let parent = root.parent().ok_or("OCR 安装目录无效。")?.canonicalize().map_err(|e| e.to_string())?;
    let root_path = parent.join(root.file_name().ok_or("OCR 安装目录无效。")?);
    let stage_path = stage.canonicalize().map_err(|e| e.to_string())?;
    if stage_path.parent() != Some(parent.as_path()) || stage_path == root_path {
        return Err("OCR 安装目录无效。".into());
    }
    // The backup is a sibling of this unique staging directory, never a shared path.
    let backup = parent.join(format!("{}-previous", stage.file_name().ok_or("OCR 安装目录无效。")?.to_string_lossy()));
    if backup.try_exists().map_err(|e| e.to_string())? { return Err("OCR 组件备份目录已存在，请重新导入。".into()); }
    let had_previous = root.try_exists().map_err(|e| e.to_string())?;
    if had_previous { rename(root, &backup).map_err(|e| format!("无法备份旧 OCR 组件：{e}"))?; }
    if let Err(error) = rename(stage, root) {
        if had_previous {
            rename(&backup, root).map_err(|rollback| format!("无法保存 OCR 组件：{error}；恢复失败：{rollback}；旧组件保留在 {}", backup.display()))?;
        }
        return Err(format!("无法保存 OCR 组件：{error}"));
    }
    if had_previous {
        // Resolve and validate the exact target before recursively removing a backup.
        let cleanup = || -> Result<(), String> {
            let path = backup.canonicalize().map_err(|e| e.to_string())?;
            if path.parent() != Some(parent.as_path()) || path == root_path || path == stage_path {
                return Err("旧组件备份目录无效。".into());
            }
            if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }.map_err(|e| e.to_string())
        };
        // Installation succeeded; a locked backup must not make the UI report failure.
        if let Err(error) = cleanup() { eprintln!("OCR installed; backup retained at {}: {error}", backup.display()); }
    }
    Ok(())
}

pub fn recognize(app: &tauri::AppHandle, image: Image) -> Result<String, String> {
    let image = &image;
    let wechat = crate::wechat_ocr::detect().map(|paths| move || {
        let result = crate::wechat_ocr::recognize(&paths, image);
        crate::wechat_ocr::record_result(&result);
        if let Ok(status) = get_ocr_status(app.clone()) { let _ = app.emit("ocr-install-status", status); }
        result
    });
    let rapid = find_engine(&install_root(app)?);
    recognize_with_order(crate::current_preferences(app).default_ocr_engine, wechat, rapid.map(|exe| move || run_engine(&exe, image)))
}

fn recognize_with_order(default: OcrEngine, wechat: Option<impl FnOnce() -> Result<String, String>>, rapid: Option<impl FnOnce() -> Result<String, String>>) -> Result<String, String> {
    match default {
        OcrEngine::Wechat => recognize_with_fallback(wechat.map(|run| run()), rapid),
        OcrEngine::Rapidocr => {
            let rapid_result = rapid.map(|run| run());
            if let Some(Ok(text)) = &rapid_result { return Ok(text.clone()); }
            recognize_with_fallback(wechat.map(|run| run()), rapid_result.map(|result| || result))
        }
    }
}

const SETUP_HELP: &str = "请在设置 → 偏好设置 → 截图翻译中配置微信 OCR，或下载后导入 RapidOCR。";
fn recognize_with_fallback(wechat: Option<Result<String, String>>, rapid: Option<impl FnOnce() -> Result<String, String>>) -> Result<String, String> {
    let wechat_error = match wechat {
        Some(Ok(text)) => return Ok(text),
        Some(Err(error)) => Some(error),
        None => None,
    };
    if let Some(run) = rapid {
        match run() {
            Ok(text) => Ok(text),
            Err(error) => Err(match wechat_error {
                Some(wechat) => format!("微信 OCR 与 RapidOCR 均识别失败。微信：{wechat}；RapidOCR：{error}"),
                None => error,
            }),
        }
    } else {
        Err(match wechat_error {
            Some(error) => format!("微信 OCR 识别失败：{error}；尚未安装 RapidOCR。{SETUP_HELP}"),
            None => format!("没有可用的 OCR 引擎。{SETUP_HELP}"),
        })
    }
}

pub(crate) fn bitmap_bytes(image: &Image) -> Vec<u8> {
    let mut bytes = vec![0u8; 54];
    bytes[..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&((54 + image.pixels.len()) as u32).to_le_bytes());
    bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&image.width.to_le_bytes());
    bytes[22..26].copy_from_slice(&(-image.height).to_le_bytes());
    bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(&image.pixels); bytes
}
fn run_engine(exe: &Path, image: &Image) -> Result<String, String> {
    if i64::from(image.width) * i64::from(image.height) > 12_000_000 { return Err("截图过大，请缩小选区后重试。".into()); }
    let encoded = base64::engine::general_purpose::STANDARD.encode(bitmap_bytes(&image));
    let input = format!("{}\n", serde_json::json!({ "image_base64": encoded }));
    let mut child = Command::new(exe).current_dir(exe.parent().ok_or("OCR 路径无效。")?)
        .args(["--ensureAscii=1", "--numThread=2", "--maxSideLen=2560", "--det=ch_PP-OCRv3_det_infer.onnx",
            "--rec=ch_PP-OCRv3_rec_infer.onnx", "--keys=ppocr_keys_v1.txt"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(NO_WINDOW)
        .spawn().map_err(|e| format!("增强 OCR 无法启动：{e}"))?;
    let mut stdin = child.stdin.take().ok_or("OCR 输入管道不可用。")?;
    let stdout = child.stdout.take().ok_or("OCR 输出管道不可用。")?;
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    let reader = std::thread::spawn(move || {
        // Limit output before parsing; a wedged or broken helper cannot exhaust memory.
        for line in BufReader::new(stdout.take(2_000_000)).lines() {
            let Ok(line) = line else { break; };
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) {
                if value.get("code").is_some() { let _ = send.send(parse_result(value)); return; }
            }
        }
    });
    let result = receive.recv_timeout(Duration::from_secs(45)).map_err(|_| "增强 OCR 未返回结果或已超时，请重试。".to_string()).and_then(|result| result);
    let _ = child.kill(); let _ = child.wait();
    let _ = writer.join(); let _ = reader.join();
    result
}
fn parse_result(value: serde_json::Value) -> Result<String, String> {
    match value["code"].as_u64() {
        Some(100) => {
            let lines = value["data"].as_array().ok_or("OCR 返回格式错误。")?;
            let text = lines.iter().filter_map(|line| line["text"].as_str()).map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
            if text.is_empty() { return Err("选区内未识别到文字，请重新框选。".into()); }
            if text.chars().count() > 12_000 { return Err("识别文字超过 12,000 字，请缩小选区。".into()); }
            Ok(text)
        }
        Some(101) => Err("选区内未识别到文字，请重新框选。".into()),
        _ => Err("增强 OCR 识别失败，请重新框选清晰的文字区域。".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct InstallFixture(PathBuf);
    impl InstallFixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("ai-translate-install-test-{}-{}", std::process::id(),
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn stage(&self) -> PathBuf {
            let path = self.0.join("install-test");
            fs::create_dir_all(path.join("models")).unwrap();
            for file in FILES { fs::write(path.join(file), b"new component").unwrap(); }
            path
        }
        fn root(&self) -> PathBuf { self.0.join(VERSION) }
    }
    impl Drop for InstallFixture {
        fn drop(&mut self) {
            if let (Ok(path), Ok(parent)) = (self.0.canonicalize(), std::env::temp_dir().canonicalize()) {
                if path.parent() == Some(parent.as_path()) { let _ = fs::remove_dir_all(path); }
            }
        }
    }

    #[test]
    fn installation_commits_a_new_engine_and_repairs_an_incomplete_directory() {
        for existing in [false, true] {
            let fixture = InstallFixture::new();
            let root = fixture.root();
            if existing {
                fs::create_dir(&root).unwrap();
                fs::write(root.join("old-component.txt"), b"incomplete").unwrap();
            }
            assert!(find_engine(&root).is_none());
            let stage = fixture.stage();
            commit_install(&stage, &root, |from, to| fs::rename(from, to)).unwrap();
            assert!(find_engine(&root).is_some());
            assert!(!root.join("old-component.txt").exists());
            assert!(!stage.exists() && !fixture.0.join("install-test-previous").exists());
        }
    }

    #[test]
    fn failed_installation_restores_the_previous_directory_or_preserves_its_backup() {
        for rollback_fails in [false, true] {
            let fixture = InstallFixture::new();
            let root = fixture.root();
            fs::create_dir(&root).unwrap();
            fs::write(root.join("old-component.txt"), b"old component").unwrap();
            let stage = fixture.stage();
            let mut calls = 0;
            let error = commit_install(&stage, &root, |from, to| {
                calls += 1;
                if calls == 2 || (rollback_fails && calls == 3) {
                    return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "injected rename failure"));
                }
                fs::rename(from, to)
            }).unwrap_err();
            assert!(error.contains("无法保存 OCR 组件"));
            let retained = if rollback_fails { fixture.0.join("install-test-previous") } else { root };
            assert_eq!(fs::read(retained.join("old-component.txt")).unwrap(), b"old component");
            assert!(find_engine(&stage).is_some());
            assert_eq!(error.contains("恢复失败"), rollback_fails);
        }
    }

    #[test]
    fn installation_does_not_overwrite_an_existing_backup() {
        let fixture = InstallFixture::new();
        let stage = fixture.stage();
        let backup = fixture.0.join("install-test-previous");
        fs::create_dir(&backup).unwrap();
        fs::write(backup.join("retained.txt"), b"previous backup").unwrap();
        let error = commit_install(&stage, &fixture.root(), |from, to| fs::rename(from, to)).unwrap_err();
        assert!(error.contains("备份目录已存在"));
        assert_eq!(fs::read(backup.join("retained.txt")).unwrap(), b"previous backup");
        assert!(!fixture.root().exists());
    }
    #[test]
    fn honors_each_default_and_runs_fallback_only_when_needed() {
        use std::cell::RefCell;
        for default in [OcrEngine::Wechat, OcrEngine::Rapidocr] {
            let names = if default == OcrEngine::Wechat { ["微信", "Rapid"] } else { ["Rapid", "微信"] };
            for primary_missing in [false, true] {
                for primary_fails in [false, true] {
                    let calls = RefCell::new(Vec::new());
                    let wechat_available = !(primary_missing && default == OcrEngine::Wechat);
                    let rapid_available = !(primary_missing && default == OcrEngine::Rapidocr);
                    let wechat = wechat_available.then_some(|| {
                        calls.borrow_mut().push("微信");
                        if primary_fails && default == OcrEngine::Wechat { Err("微信超时".into()) } else { Ok("微信结果".into()) }
                    });
                    let rapid = rapid_available.then_some(|| {
                        calls.borrow_mut().push("Rapid");
                        if primary_fails && default == OcrEngine::Rapidocr { Err("Rapid超时".into()) } else { Ok("Rapid结果".into()) }
                    });
                    let text = recognize_with_order(default, wechat, rapid).unwrap();
                    if primary_missing {
                        assert_eq!(*calls.borrow(), vec![names[1]]);
                        assert_eq!(text, format!("{}结果", names[1]));
                    } else if primary_fails {
                        assert_eq!(*calls.borrow(), names.to_vec());
                        assert_eq!(text, format!("{}结果", names[1]));
                    } else {
                        assert_eq!(*calls.borrow(), vec![names[0]]);
                        assert_eq!(text, format!("{}结果", names[0]));
                    }
                }
            }
            let error = recognize_with_order(default, Some(|| Err("微信错误".into())), Some(|| Err("Rapid错误".into()))).unwrap_err();
            assert!(error.contains("微信错误") && error.contains("Rapid错误"));
            let absent: Option<fn() -> Result<String, String>> = None;
            assert!(recognize_with_order(default, absent, absent).unwrap_err().contains("没有可用的 OCR 引擎"));
        }
    }
    #[test]
    fn legacy_preferences_keep_wechat_default_and_selected_engine_round_trips() {
        let mut preferences: crate::UserPreferences = serde_json::from_value(serde_json::json!({"autoSelection": true, "keepOnTop": false})).unwrap();
        assert_eq!(preferences.default_ocr_engine, OcrEngine::Wechat);
        preferences.default_ocr_engine = OcrEngine::Rapidocr;
        let value = serde_json::to_value(preferences).unwrap();
        assert_eq!(value["defaultOcrEngine"], "rapidocr");
        assert_eq!(serde_json::from_value::<crate::UserPreferences>(value).unwrap().default_ocr_engine, OcrEngine::Rapidocr);
        assert!(serde_json::from_value::<OcrEngine>(serde_json::json!("unknown")).is_err());
    }
    #[test]
    fn routes_only_to_wechat_and_rapid_and_reports_missing_or_failed_engines() {
        assert_eq!(recognize_with_fallback(Some(Ok("微信结果".into())), Some(|| panic!("must not run RapidOCR"))).unwrap(), "微信结果");
        assert_eq!(recognize_with_fallback(None, Some(|| Ok("RapidOCR结果".into()))).unwrap(), "RapidOCR结果");
        assert_eq!(recognize_with_fallback(Some(Err("超时".into())), Some(|| Ok("备用结果".into()))).unwrap(), "备用结果");
        let no_rapid: Option<fn() -> Result<String, String>> = None;
        let absent = recognize_with_fallback(None, no_rapid).unwrap_err();
        assert!(absent.contains("没有可用的 OCR 引擎") && absent.contains(SETUP_HELP));
        let failed = recognize_with_fallback(Some(Err("超时".into())), no_rapid).unwrap_err();
        assert!(failed.contains("超时") && failed.contains("尚未安装 RapidOCR"));
        let both = recognize_with_fallback(Some(Err("超时".into())), Some(|| Err("进程无法启动".into()))).unwrap_err();
        assert!(both.contains("均识别失败") && both.contains("超时") && both.contains("进程无法启动"));
    }
    #[test]
    fn rejects_invalid_packages_and_unsafe_paths() {
        assert!(verify(b"corrupt package").is_err());
        for path in ["../x", "a/../../x", "C:/x", "\\\\server\\x", "/tmp/x"] { assert!(!safe_archive_path(path)); }
        assert!(safe_archive_path("RapidOCR/models/chinese.onnx"));
        assert!(parse_result(serde_json::json!({"code":101})).is_err());
        assert_eq!(parse_result(serde_json::json!({"code":100,"data":[{"text":"你好 Hello 123"}]})).unwrap(), "你好 Hello 123");
    }
    #[test]
    #[ignore = "Explicit local integration check using a previously downloaded official package"]
    fn enhanced_ocr_reads_mixed_sample() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("{VERSION}-minimal"));
        if find_engine(&root).is_none() {
            let bytes = fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/rapidocr-v0.2.0.7z")).unwrap();
            unpack(&bytes, &root).unwrap();
        }
        let text = run_engine(&find_engine(&root).unwrap(), &crate::screenshot::ocr_sample()).unwrap();
        assert!(text.contains("你好世界") && text.contains("Hello Windows 123"), "{text}");
    }
}
