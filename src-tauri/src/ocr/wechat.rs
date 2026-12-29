//! WeChat 4.x OCR adapter. Protocol reference (not a bundled dependency):
//! https://github.com/swigger/wechat-ocr/tree/master/pb
//! Tencent binaries stay in the user's installation. The private ABI is loaded
//! only in a short-lived helper, inside a kill-on-close Windows job.
use std::{ffi::{c_void, OsStr}, fs, io::{Read, Write}, os::windows::{process::CommandExt, io::AsRawHandle},
    path::{Path, PathBuf}, process::{Command, Stdio}, sync::mpsc, time::{Duration, Instant}};
use serde::{Deserialize, Serialize};
use windows::{core::{PCSTR, PCWSTR}, Win32::{Foundation::{CloseHandle, HANDLE}, System::{
    Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
    LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH},
    JobObjects::{CreateJobObjectW, SetInformationJobObject, AssignProcessToJobObject, JobObjectExtendedLimitInformation,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE},
}}};

const HELPER: &str = "--wechat-ocr-helper";
pub(crate) const PATH_ACCOUNT: &str = "wechat-ocr-install-path";
const TIMEOUT: Duration = Duration::from_secs(30);
static LAST_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
pub(crate) fn last_error() -> Option<String> { LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()).clone() }
pub(crate) fn record_result(result: &Result<String, String>) {
    *LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = result.as_ref().err().cloned();
}
use crate::wide_null as wide;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Paths { pub exe: PathBuf, runtime: PathBuf, plugin: PathBuf }
fn newest_runtime(root: &Path) -> Option<PathBuf> {
    let mut versions = fs::read_dir(root).ok()?.flatten().map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.join("mmmojo_64.dll").is_file()).collect::<Vec<_>>();
    versions.sort_by_key(|path| version_key(path.file_name()?.to_str()?));
    versions.pop()
}
fn version_key(name: &str) -> Option<Vec<u32>> { name.split('.').map(str::parse).collect::<Result<Vec<_>, _>>().ok() }
fn plugin_path() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("APPDATA")?).join("Tencent/xwechat/XPlugin/Plugins/WeChatOcr");
    let mut paths = fs::read_dir(root).ok()?.flatten().map(|entry| entry.path())
        .filter(|path| path.join("extracted/wxocr.dll").is_file()).collect::<Vec<_>>();
    paths.sort_by_key(|path| path.file_name().and_then(|name| name.to_str()).and_then(version_key));
    Some(paths.pop()?.join("extracted/wxocr.dll"))
}
fn paths_from_exe(exe: PathBuf) -> Option<Paths> {
    if !exe.file_name()?.to_str()?.eq_ignore_ascii_case("Weixin.exe") || !exe.is_file() { return None; }
    let runtime = newest_runtime(exe.parent()?)?;
    Some(Paths { exe, runtime, plugin: plugin_path()? })
}
fn registry_path(key: &str) -> Option<PathBuf> {
    let key = wide(key); let name = wide("InstallLocation");
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut buffer = [0u16; 2048]; let mut bytes = std::mem::size_of_val(&buffer) as u32;
        let result = unsafe { RegGetValueW(hive, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ,
            None, Some(buffer.as_mut_ptr().cast()), Some(&mut bytes)) };
        if result.is_ok() && bytes > 2 && bytes as usize <= std::mem::size_of_val(&buffer) {
            return Some(PathBuf::from(String::from_utf16_lossy(&buffer[..bytes as usize / 2 - 1]).trim_matches('"')));
        }
    }
    None
}
pub(crate) fn detect() -> Option<Paths> {
    if let Ok(entry) = crate::account_entry(PATH_ACCOUNT) {
        if let Ok(path) = entry.get_password() { if let Some(paths) = paths_from_exe(PathBuf::from(path)) { return Some(paths); } }
    }
    for key in [r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Weixin",
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Weixin"] {
        if let Some(root) = registry_path(key) { if let Some(paths) = paths_from_exe(root.join("Weixin.exe")) { return Some(paths); } }
    }
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(variable) {
            if let Some(paths) = paths_from_exe(PathBuf::from(root).join("Tencent/Weixin/Weixin.exe")) { return Some(paths); }
        }
    }
    None
}
#[tauri::command]
pub async fn choose_wechat_ocr_path(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri::Manager;
    let owner = app.get_webview_window("settings").and_then(|window| window.hwnd().ok()).map(|hwnd| hwnd.0 as isize).unwrap_or(0);
    tauri::async_runtime::spawn_blocking(move || {
        super::enhanced::pick_file(owner, "选择微信 4.x 程序", "微信程序 (Weixin.exe)", "Weixin.exe")
            .map(|path| path.map(|path| path.to_string_lossy().into_owned()))
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn set_wechat_ocr_path(app: tauri::AppHandle, path: String) -> Result<super::enhanced::Status, String> {
    let entry = crate::account_entry(PATH_ACCOUNT)?;
    let path = path.trim().trim_matches('"');
    if path.is_empty() {
        match entry.delete_credential() { Ok(()) | Err(keyring::Error::NoEntry) => {}, Err(e) => return Err(e.to_string()) }
    } else {
        let exe = PathBuf::from(path);
        let exe = if exe.is_dir() { exe.join("Weixin.exe") } else { exe };
        let paths = paths_from_exe(exe).ok_or("未找到微信 4.x 的 Weixin.exe、运行库或 OCR 插件。请先在微信中使用一次图片文字提取，再重试。")?;
        entry.set_password(&paths.exe.to_string_lossy()).map_err(|e| e.to_string())?;
    }
    *LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    super::enhanced::get_ocr_status(app)
}

#[derive(Serialize, Deserialize)]
struct Request { paths: Paths, image: PathBuf }
struct TemporaryImage(PathBuf);
impl Drop for TemporaryImage { fn drop(&mut self) {
    // Killing the job is asynchronous; allow the OCR reader to release its file.
    for _ in 0..20 {
        match fs::remove_file(&self.0) {
            Ok(()) => return,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => std::thread::sleep(Duration::from_millis(25)),
        }
    }
} }
struct Job(HANDLE);
impl Drop for Job { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }
pub(crate) fn recognize(paths: &Paths, image: &super::screenshot::Image) -> Result<String, String> {
    recognize_with_helper(paths, image, &std::env::current_exe().map_err(|e| e.to_string())?)
}
fn recognize_with_helper(paths: &Paths, image: &super::screenshot::Image, helper: &Path) -> Result<String, String> {
    let pixels = i64::from(image.width) * i64::from(image.height);
    if image.width <= 0 || image.height <= 0 || pixels > 12_000_000 || pixels * 4 != image.pixels.len() as i64 {
        return Err("截图过大或尺寸无效，请缩小选区。".into());
    }
    let file = std::env::temp_dir().join(format!("duuink-ocr-{}-{}.bmp", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    let mut output = fs::OpenOptions::new().write(true).create_new(true).open(&file).map_err(|e| e.to_string())?;
    let cleanup = TemporaryImage(file.clone());
    // A 2x enlargement gives small text more pixels within the image budget.
    let enlarged = (image.height < 1000 && image.width <= 2000 && i64::from(image.width) * i64::from(image.height) <= 3_000_000)
        .then(|| super::screenshot::enlarge(image));
    output.write_all(&super::enhanced::bitmap_bytes(enlarged.as_ref().unwrap_or(image))).map_err(|e| e.to_string())?; drop(output);
    let job = unsafe {
        let job = Job(CreateJobObjectW(None, None).map_err(|e| e.to_string())?);
        let info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION { BasicLimitInformation: windows::Win32::System::JobObjects::JOBOBJECT_BASIC_LIMIT_INFORMATION {
            LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, ..Default::default() }, ..Default::default() };
        SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &info as *const _ as *const c_void,
            std::mem::size_of_val(&info) as u32).map_err(|e| e.to_string())?;
        job
    };
    let mut child = Command::new(helper).arg(HELPER)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(crate::CREATE_NO_WINDOW)
        .spawn().map_err(|e| e.to_string())?;
    // The helper blocks on stdin until it belongs to the job, so all OCR
    // descendants inherit the job before any Tencent code is loaded.
    if let Err(error) = unsafe { AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())) } {
        let _ = child.kill(); let _ = child.wait(); return Err(error.to_string());
    }
    let input = serde_json::to_vec(&Request { paths: Paths { exe: paths.exe.clone(), runtime: paths.runtime.clone(), plugin: paths.plugin.clone() }, image: file }).map_err(|e| e.to_string())?;
    if let Err(error) = child.stdin.take().ok_or("OCR 输入管道不可用。")?.write_all(&input) {
        let _ = child.kill(); let _ = child.wait(); return Err(error.to_string());
    }
    let stdout = child.stdout.take().ok_or("OCR 输出管道不可用。")?;
    let (send, receive) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.take(256_001).read_to_end(&mut bytes).map_err(|e| e.to_string())
            .and_then(|_| if bytes.len() > 256_000 { Err("OCR 输出过大。".into()) } else {
                serde_json::from_slice::<Result<String, String>>(&bytes).map_err(|_| "微信 OCR 返回格式无效。".to_string()).and_then(|result| result)
            });
        let _ = send.send(result);
    });
    let result = receive.recv_timeout(TIMEOUT).map_err(|_| "微信 OCR 超时。".to_string()).and_then(|result| result);
    drop(job); // Close descendants and inherited pipe handles even after a crash.
    let _ = child.kill(); let _ = child.wait(); let _ = reader.join(); drop(cleanup);
    result
}

pub fn run_helper_if_requested() -> bool {
    if std::env::args_os().nth(1).as_deref() != Some(OsStr::new(HELPER)) { return false; }
    let result = (|| {
        let mut bytes = Vec::new(); std::io::stdin().take(16_385).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() > 16_384 { return Err("OCR 请求过大。".into()); }
        let request: Request = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        unsafe { native_recognize(request) }
    })();
    let _ = serde_json::to_writer(std::io::stdout(), &result); let _ = std::io::stdout().flush();
    // The callback pointers and loaded ABI live until this process exits. The
    // parent's job closes all descendants; nothing is loaded into the UI process.
    std::process::exit(if result.is_ok() { 0 } else { 1 });
}

type Ptr = *mut c_void;
type SetOption = unsafe extern "C" fn(Ptr, i32, ...);
struct Api {
    read: unsafe extern "C" fn(*const c_void, *mut u32) -> *const c_void,
    remove_read: unsafe extern "C" fn(*const c_void),
}
struct Callback { api: Api, send: mpsc::SyncSender<(u32, Vec<u8>)> }
unsafe extern "C" fn on_push(id: u32, info: *const c_void, user: Ptr) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if info.is_null() || user.is_null() { return; }
        let callback = &*(user as *const Callback); let mut size = 0;
        let data = (callback.api.read)(info, &mut size);
        if !data.is_null() && size <= 2_000_000 {
            if id == 10001 || id == 10011 {
                let _ = callback.send.try_send((id, std::slice::from_raw_parts(data.cast::<u8>(), size as usize).to_vec()));
            }
        }
        (callback.api.remove_read)(info);
    }));
}
unsafe extern "C" fn on_connect(_connected: bool, _user: Ptr) {}
unsafe extern "C" fn on_event(_user: Ptr) {}
unsafe extern "C" fn on_launch_failed(_error: i32, _user: Ptr) {}
unsafe extern "C" fn on_error(_message: *const u8, _size: i32, _user: Ptr) {}
unsafe fn native_recognize(request: Request) -> Result<String, String> {
    let runtime = wide(&request.paths.runtime); let exe = wide(&request.paths.exe);
    let plugin_dir = wide(request.paths.plugin.parent().ok_or("OCR 插件路径无效。")?);
    let dll = wide(request.paths.runtime.join("mmmojo_64.dll"));
    let module = LoadLibraryExW(PCWSTR(dll.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH).map_err(|e| format!("微信运行库无法加载：{e}"))?;
    macro_rules! symbol { ($name:literal, $ty:ty) => {{
        let function = GetProcAddress(module, PCSTR(concat!($name, "\0").as_ptr())).ok_or(concat!("微信运行库缺少 ", $name))?;
        std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(function)
    }}; }
    let initialize = symbol!("InitializeMMMojo", unsafe extern "C" fn(i32, *const *const u8));
    let create = symbol!("CreateMMMojoEnvironment", unsafe extern "C" fn() -> Ptr);
    let callbacks = symbol!("SetMMMojoEnvironmentCallbacks", SetOption);
    let params = symbol!("SetMMMojoEnvironmentInitParams", SetOption);
    let switch = symbol!("AppendMMSubProcessSwitchNative", unsafe extern "C" fn(Ptr, *const u8, *const u16));
    let start = symbol!("StartMMMojoEnvironment", unsafe extern "C" fn(Ptr));
    let create_info = symbol!("CreateMMMojoWriteInfo", unsafe extern "C" fn(i32, bool, u32) -> Ptr);
    let write = symbol!("GetMMMojoWriteInfoRequest", unsafe extern "C" fn(Ptr, usize) -> Ptr);
    let send = symbol!("SendMMMojoWriteInfo", unsafe extern "C" fn(Ptr, Ptr) -> bool);
    let (sender, receiver) = mpsc::sync_channel(8);
    let callback = Box::into_raw(Box::new(Callback { api: Api {
        read: symbol!("GetMMMojoReadInfoRequest", unsafe extern "C" fn(*const c_void, *mut u32) -> *const c_void),
        remove_read: symbol!("RemoveMMMojoReadInfo", unsafe extern "C" fn(*const c_void)),
    }, send: sender }));
    initialize(0, std::ptr::null());
    let env = create(); if env.is_null() { return Err("无法创建微信 OCR 通信环境。".into()); }
    callbacks(env, 0, callback); callbacks(env, 1, on_push as unsafe extern "C" fn(u32, *const c_void, Ptr));
    callbacks(env, 2, on_push as unsafe extern "C" fn(u32, *const c_void, Ptr));
    callbacks(env, 3, on_push as unsafe extern "C" fn(u32, *const c_void, Ptr));
    callbacks(env, 4, on_connect as unsafe extern "C" fn(bool, Ptr));
    callbacks(env, 5, on_event as unsafe extern "C" fn(Ptr));
    callbacks(env, 6, on_event as unsafe extern "C" fn(Ptr));
    callbacks(env, 7, on_launch_failed as unsafe extern "C" fn(i32, Ptr));
    callbacks(env, 8, on_error as unsafe extern "C" fn(*const u8, i32, Ptr));
    params(env, 0, 1i32); params(env, 2, exe.as_ptr());
    switch(env, c"no-sandbox".as_ptr().cast(), wide("").as_ptr());
    switch(env, c"user-lib-dir".as_ptr().cast(), runtime.as_ptr());
    switch(env, c"type".as_ptr().cast(), wide("wxocr").as_ptr());
    switch(env, c"app-path".as_ptr().cast(), plugin_dir.as_ptr());
    start(env);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let (id, bytes) = receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())).map_err(|_| "微信 OCR 初始化超时。")?;
        if id == 10001 { if scalar(&bytes, 1)? != Some(1) { return Err("当前微信版本不支持 OCR 调用。".into()); } break; }
    }
    let mut data = vec![8, 2]; field_bytes(&mut data, 2, request.image.to_string_lossy().as_bytes());
    field_bytes(&mut data, 6, &[8, 1, 16, 1, 24, 0]);
    let info = create_info(1, false, 10010); if info.is_null() { return Err("无法创建 OCR 请求。".into()); }
    let buffer = write(info, data.len()); if buffer.is_null() { return Err("无法写入 OCR 请求。".into()); }
    std::ptr::copy_nonoverlapping(data.as_ptr(), buffer.cast(), data.len());
    if !send(env, info) { return Err("发送微信 OCR 请求失败。".into()); }
    let deadline = Instant::now() + Duration::from_secs(18);
    loop {
        let (id, bytes) = receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())).map_err(|_| "微信 OCR 识别超时。")?;
        if id == 10011 && scalar(&bytes, 1)? == Some(2) { return parse_response(&bytes); }
    }
}

// A bounded protobuf wire reader for the handful of fields used by OCR4.
// Reject malformed lengths/varints; unknown fields are skipped for compatibility.
fn varint(bytes: &mut &[u8]) -> Result<u64, String> {
    let mut value = 0;
    for shift in (0..70).step_by(7) {
        let (&byte, rest) = bytes.split_first().ok_or("OCR 数据截断。")?; *bytes = rest;
        if shift == 63 && byte > 1 { return Err("OCR 数值溢出。".into()); }
        value |= u64::from(byte & 127) << shift;
        if byte < 128 { return Ok(value); }
    }
    Err("OCR 数值无效。".into())
}
enum Value<'a> { Scalar(u64), Bytes(&'a [u8]), Other }
fn fields(mut bytes: &[u8]) -> Result<Vec<(u32, Value<'_>)>, String> {
    let mut result = Vec::new();
    while !bytes.is_empty() {
        if result.len() >= 50_000 { return Err("OCR 字段过多。".into()); }
        let key = varint(&mut bytes)?;
        if key >> 3 == 0 || key >> 3 > 0x1fff_ffff { return Err("OCR 字段无效。".into()); }
        let value = match key & 7 {
            0 => Value::Scalar(varint(&mut bytes)?),
            wire @ (1 | 2 | 5) => {
                let size = match wire { 1 => 8, 5 => 4, _ => usize::try_from(varint(&mut bytes)?).map_err(|_| "OCR 长度无效。")? };
                if size > bytes.len() { return Err("OCR 长度越界。".into()); }
                let (data, rest) = bytes.split_at(size); bytes = rest;
                if wire == 2 { Value::Bytes(data) } else { Value::Other }
            },
            _ => return Err("OCR 编码不支持。".into()),
        };
        result.push(((key >> 3) as u32, value));
    }
    Ok(result)
}
fn scalar(bytes: &[u8], tag: u32) -> Result<Option<u64>, String> {
    Ok(fields(bytes)?.into_iter().find_map(|(field, value)| match value { Value::Scalar(value) if field == tag => Some(value), _ => None }))
}
fn put_varint(output: &mut Vec<u8>, mut value: u64) {
    while value >= 128 { output.push(value as u8 | 128); value >>= 7; } output.push(value as u8);
}
fn field_bytes(output: &mut Vec<u8>, tag: u32, bytes: &[u8]) {
    put_varint(output, u64::from(tag) * 8 + 2); put_varint(output, bytes.len() as u64); output.extend_from_slice(bytes);
}
fn parse_response(bytes: &[u8]) -> Result<String, String> {
    if scalar(bytes, 2)?.unwrap_or(0) != 0 { return Err("微信 OCR 识别失败。".into()); }
    let mut lines = Vec::new(); let mut total = 0;
    for (tag, value) in fields(bytes)? {
        if let (3, Value::Bytes(result)) = (tag, value) {
            for (tag, value) in fields(result)? {
                if let (3, Value::Bytes(line)) = (tag, value) {
                    for (tag, value) in fields(line)? {
                        if let (2, Value::Bytes(text)) = (tag, value) {
                            let text = std::str::from_utf8(text).map_err(|_| "OCR 文本编码无效。")?.trim();
                            if !text.is_empty() { total += text.chars().count() + usize::from(!lines.is_empty());
                                if total > crate::selection::state::MAX_SELECTION_CHARACTERS { return Err("识别文字超过 12,000 字，请缩小截图区域。".into()); }
                                lines.push(text.to_owned()); }
                        }
                    }
                }
            }
        }
    }
    if lines.is_empty() { Err("选区内未识别到文字，请重新框选。".into()) } else { Ok(lines.join("\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_mixed_lines_and_rejects_malformed_or_failed_responses() {
        let mut result = Vec::new();
        for text in ["你好世界", "Hello Windows 123"] { let mut line = Vec::new(); field_bytes(&mut line, 2, text.as_bytes()); field_bytes(&mut result, 3, &line); }
        let mut response = vec![8, 2, 16, 0]; field_bytes(&mut response, 3, &result);
        assert_eq!(parse_response(&response).unwrap(), "你好世界\nHello Windows 123");
        assert!(parse_response(&[16, 1]).is_err()); assert!(parse_response(&[26, 255]).is_err());
        assert!(parse_response(&[]).is_err()); assert!(fields(&[0]).is_err());
        assert!(fields(&[8, 255, 255, 255, 255, 255, 255, 255, 255, 255, 2]).is_err());
        assert!(version_key("4.10.0.0") > version_key("4.9.0.0"));
        let mut line = Vec::new(); field_bytes(&mut line, 2, "字".repeat(12_001).as_bytes());
        let mut result = Vec::new(); field_bytes(&mut result, 3, &line);
        let mut response = Vec::new(); field_bytes(&mut response, 3, &result);
        assert!(parse_response(&response).is_err());
        let paths = Paths { exe: "missing".into(), runtime: "missing".into(), plugin: "missing".into() };
        assert!(recognize_with_helper(&paths, &crate::ocr::screenshot::Image { width: 1, height: 1, pixels: vec![] }, Path::new("missing")).is_err());
    }
    #[test]
    #[ignore = "Explicit local test: requires installed WeChat 4.x and a built Duuink.exe; no translation API"]
    fn installed_wechat_reads_mixed_sample() {
        let paths = detect().expect("WeChat OCR must be installed");
        let helper = std::env::var_os("WECHAT_OCR_TEST_EXE").map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug/Duuink.exe"));
        let temporary_files = || fs::read_dir(std::env::temp_dir()).unwrap().flatten().map(|entry| entry.path())
            .filter(|path| path.file_name().unwrap().to_string_lossy().starts_with(&format!("duuink-ocr-{}-", std::process::id())))
            .collect::<std::collections::BTreeSet<_>>();
        let before = temporary_files();
        // Unit-test executables do not implement main's helper dispatch. Run the
        // built app explicitly via the same helper protocol for this smoke test.
        for size in [16, 24, 32] {
            let image = crate::ocr::screenshot::ocr_sample_with_font(size);
            let started = Instant::now();
            let text = recognize_with_helper(&paths, &image, &helper).unwrap();
            eprintln!("WeChat OCR {size}px ({:?}): {text}", started.elapsed());
            let compact = text.split_whitespace().collect::<String>();
            assert!(compact.contains("HelloWindows123"), "{text}");
            // 16px is a quality probe, not a promise of perfect recognition.
            // WeChat can misread strokes at this size.
            if size >= 24 { assert_eq!(compact, "你好世界HelloWindows123", "{text}"); }
        }
        let broken = Paths { exe: paths.exe, runtime: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/nonexistent-wechat-runtime"), plugin: paths.plugin };
        assert!(recognize_with_helper(&broken, &crate::ocr::screenshot::ocr_sample(), &helper).is_err());
        assert_eq!(temporary_files(), before, "success and failure must clean temporary images");
    }
}
