//! Transient, local screen capture. Captured bitmaps stay in memory; only the
//! optional WeChat OCR helper writes a temporary BMP in `%TEMP%`.
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{core::w, Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{Dwm::{DwmFlush, DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED}, Gdi::*},
    UI::{HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        Input::KeyboardAndMouse::{SetCapture, ReleaseCapture}, WindowsAndMessaging::*},
}};

static ACTIVE: AtomicBool = AtomicBool::new(false);
pub fn is_active() -> bool { ACTIVE.load(Ordering::Acquire) }
pub struct CaptureGuard;
impl CaptureGuard {
    pub fn acquire() -> Result<Self, String> {
        ACTIVE.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self).map_err(|_| "截图识别正在进行，请稍候。".into())
    }
}
impl Drop for CaptureGuard { fn drop(&mut self) { ACTIVE.store(false, Ordering::Release); } }

// Run on the window's UI thread so the hide is applied before synchronizing DWM.
pub(crate) fn hide_without_transition(hwnd: HWND, previously_disabled: bool, hide: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    struct RestoreTransitions(HWND, i32);
    impl Drop for RestoreTransitions {
        fn drop(&mut self) {
            unsafe { let _ = DwmSetWindowAttribute(self.0, DWMWA_TRANSITIONS_FORCEDISABLED,
                (&self.1 as *const i32).cast(), std::mem::size_of::<i32>() as u32); }
        }
    }
    let disabled = 1i32;
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED,
        (&disabled as *const i32).cast(), std::mem::size_of::<i32>() as u32) }
        .map_err(|error| format!("无法关闭截图窗口的隐藏动画：{error}"))?;
    let _restore = RestoreTransitions(hwnd, i32::from(previously_disabled));
    hide()?;
    unsafe { DwmFlush() }.map_err(|error| format!("无法等待截图窗口隐藏完成：{error}"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region { pub x: i32, pub y: i32, pub width: i32, pub height: i32 }
fn selection(a: POINT, b: POINT, width: i32, height: i32) -> Option<Region> {
    let left = a.x.min(b.x).clamp(0, width);
    let top = a.y.min(b.y).clamp(0, height);
    let right = a.x.max(b.x).clamp(0, width);
    let bottom = a.y.max(b.y).clamp(0, height);
    (right - left >= 4 && bottom - top >= 4)
        .then_some(Region { x: left, y: top, width: right - left, height: bottom - top })
}

pub struct Image { pub width: i32, pub height: i32, pub pixels: Vec<u8> }

// Engine-independent BGRA preprocessing for small screenshot text.
pub(crate) fn enlarge(image: &Image) -> Image {
    let width = image.width as usize; let height = image.height as usize;
    let mut pixels = vec![0; width * height * 16];
    for y in 0..height * 2 {
        for x in 0..width * 2 {
            let x0 = x / 2; let y0 = y / 2;
            let x1 = (x0 + 1).min(width - 1); let y1 = (y0 + 1).min(height - 1);
            for channel in 0..4 {
                let read = |x: usize, y: usize| u32::from(image.pixels[(y * width + x) * 4 + channel]);
                let top = read(x0, y0) * (2 - x % 2) as u32 + read(x1, y0) * (x % 2) as u32;
                let bottom = read(x0, y1) * (2 - x % 2) as u32 + read(x1, y1) * (x % 2) as u32;
                pixels[(y * width * 2 + x) * 4 + channel] = ((top * (2 - y % 2) as u32 + bottom * (y % 2) as u32) / 4) as u8;
            }
        }
    }
    Image { width: image.width * 2, height: image.height * 2, pixels }
}

// A top-down BGRA DIB with its own DC. All handles stay on the capture thread.
struct Dib { dc: HDC, bitmap: HBITMAP, previous: HGDIOBJ, bits: *mut u8, width: i32, height: i32 }
impl Dib {
    unsafe fn new(width: i32, height: i32) -> windows::core::Result<Self> {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() { return Err(windows::core::Error::from_win32()); }
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height,
            biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default()
        }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bitmap) => bitmap,
            Err(error) => { let _ = DeleteDC(dc); return Err(error); }
        };
        let previous = SelectObject(dc, bitmap.into());
        Ok(Self { dc, bitmap, previous, bits: bits.cast(), width, height })
    }
    unsafe fn pixels(&self) -> &[u8] {
        std::slice::from_raw_parts(self.bits, self.width as usize * self.height as usize * 4)
    }
}

#[cfg(test)]
pub(crate) fn ocr_sample() -> Image {
    ocr_sample_with_font(32)
}
#[cfg(test)]
pub(crate) fn ocr_sample_with_font(font_size: i32) -> Image {
    unsafe {
        let dib = Dib::new(640, 90).unwrap();
        let _ = PatBlt(dib.dc, 0, 0, 640, 90, WHITENESS);
        let font = CreateFontW(font_size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY,
            DEFAULT_PITCH.0 as u32, w!("Microsoft YaHei"));
        let old = SelectObject(dib.dc, font.into());
        SetTextColor(dib.dc, COLORREF(0)); SetBkColor(dib.dc, COLORREF(0xffffff));
        let text: Vec<u16> = "你好世界 Hello Windows 123".encode_utf16().collect();
        let _ = TextOutW(dib.dc, 16, 20, &text);
        SelectObject(dib.dc, old); let _ = DeleteObject(font.into());
        let _ = GdiFlush();
        let mut pixels = dib.pixels().to_vec();
        for pixel in pixels.chunks_exact_mut(4) { pixel[3] = 255; }
        Image { width: 640, height: 90, pixels }
    }
}
impl Drop for Dib {
    fn drop(&mut self) { unsafe {
        SelectObject(self.dc, self.previous);
        let _ = DeleteObject(self.bitmap.into());
        let _ = DeleteDC(self.dc);
    } }
}

struct Pen(HPEN);
impl Pen {
    unsafe fn solid(width: i32, color: COLORREF) -> Self {
        Self(CreatePen(PS_SOLID, width, color))
    }
}
impl Drop for Pen {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe { let _ = DeleteObject(self.0.into()); }
        }
    }
}

struct Overlay {
    original: Dib, dimmed: Dib, frame: Dib, border_pen: Pen, start: Option<POINT>, end: POINT,
    selected: Option<Region>, done: bool,
}
unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_NCCREATE {
        let create = &*(l.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
    }
    let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Overlay;
    if state.is_null() { return DefWindowProcW(hwnd, message, w, l); }
    let state = &mut *state;
    let point = || POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
    match message {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let window_dc = BeginPaint(hwnd, &mut paint);
            // Compose the entire frame offscreen before presenting it. Reuse this
            // DIB across mouse moves so rapid drags never expose partial drawing.
            let dc = state.frame.dc;
            let _ = BitBlt(dc, 0, 0, state.original.width, state.original.height, Some(state.dimmed.dc), 0, 0, SRCCOPY);
            if let Some(region) = state.start.and_then(|a| selection(a, state.end, state.original.width, state.original.height)) {
                let _ = BitBlt(dc, region.x, region.y, region.width, region.height, Some(state.original.dc), region.x, region.y, SRCCOPY);
                let old_pen = SelectObject(dc, state.border_pen.0.into());
                let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
                let _ = Rectangle(dc, region.x, region.y, region.x + region.width, region.y + region.height);
                SelectObject(dc, old_brush); SelectObject(dc, old_pen);
            }
            // Keep instructions next to the cursor, including on secondary monitors.
            SetBkMode(dc, TRANSPARENT); SetTextColor(dc, COLORREF(0x00ffffff));
            let mut hint: Vec<u16> = "拖动框选 · 松开翻译 · Esc / 右键取消".encode_utf16().collect();
            let x = state.end.x.clamp(16, (state.original.width - 380).max(16));
            let y = (state.end.y + 24).clamp(16, (state.original.height - 40).max(16));
            let mut rect = RECT { left: x, top: y, right: x + 365, bottom: y + 28 };
            let _ = DrawTextW(dc, &mut hint, &mut rect, DT_SINGLELINE | DT_VCENTER);
            let _ = BitBlt(window_dc, 0, 0, state.frame.width, state.frame.height, Some(dc), 0, 0, SRCCOPY);
            let _ = EndPaint(hwnd, &paint);
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => { state.start = Some(point()); state.end = point(); SetCapture(hwnd); }
        WM_MOUSEMOVE => { state.end = point(); let _ = InvalidateRect(Some(hwnd), None, false); }
        WM_LBUTTONUP => {
            if let Some(start) = state.start.take() {
                state.selected = selection(start, point(), state.original.width, state.original.height);
                // A stray click is not a screenshot; allow another drag.
                if state.selected.is_some() { state.done = true; }
                let _ = ReleaseCapture();
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
        WM_RBUTTONDOWN | WM_CLOSE => { state.done = true; }
        WM_KEYDOWN if w.0 == 27 => { state.done = true; }
        WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => { state.done = true; }
        WM_DISPLAYCHANGE => { state.done = true; }
        WM_NCDESTROY => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); }
        _ => return DefWindowProcW(hwnd, message, w, l),
    }
    LRESULT(0)
}

pub fn capture() -> Result<Option<Image>, String> {
    unsafe { capture_inner().map_err(|error| format!("无法截图：{error}")) }
}
unsafe fn capture_inner() -> windows::core::Result<Option<Image>> {
    let previous_dpi = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    struct RestoreDpi(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT);
    impl Drop for RestoreDpi { fn drop(&mut self) { unsafe { SetThreadDpiAwarenessContext(self.0); } } }
    let _dpi = RestoreDpi(previous_dpi);
    let x = GetSystemMetrics(SM_XVIRTUALSCREEN); let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let width = GetSystemMetrics(SM_CXVIRTUALSCREEN); let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);
    if width <= 0 || height <= 0 || width > 32767 || height > 32767 || i64::from(width) * i64::from(height) > 64_000_000 {
        return Err(windows::core::Error::new(windows::core::HRESULT(0x80070057u32 as i32), "屏幕尺寸超出截图支持范围。"));
    }
    let original = Dib::new(width, height)?;
    let screen = GetDC(None);
    let _ = DwmFlush();
    let copied = BitBlt(original.dc, 0, 0, width, height, Some(screen), x, y, SRCCOPY | CAPTUREBLT);
    ReleaseDC(None, screen); copied?;
    let _ = GdiFlush();
    let dimmed = Dib::new(width, height)?;
    let dest = std::slice::from_raw_parts_mut(dimmed.bits, width as usize * height as usize * 4);
    for (dest, src) in dest.iter_mut().zip(original.pixels()) { *dest = (u16::from(*src) * 55 / 100) as u8; }
    let frame = Dib::new(width, height)?;
    let mut cursor = POINT::default(); let _ = GetCursorPos(&mut cursor);
    let mut state = Box::new(Overlay { original, dimmed, frame, border_pen: Pen::solid(2, COLORREF(0x00df9a56)), start: None, end: POINT { x: cursor.x - x, y: cursor.y - y }, selected: None, done: false });
    let class = w!("DuuinkScreenshot");
    let wc = WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: class,
        hCursor: LoadCursorW(None, IDC_CROSS)?, ..Default::default() };
    // The class is process-wide and reused by later captures.
    RegisterClassW(&wc);
    let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class, w!("截图翻译"), WS_POPUP,
        x, y, width, height, None, None, None, Some((&mut *state as *mut Overlay).cast()))?;
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let _ = UpdateWindow(hwnd);
    let mut msg = MSG::default();
    while !state.done {
        let got = GetMessageW(&mut msg, None, 0, 0).0;
        if got <= 0 { break; }
        let _ = TranslateMessage(&msg); DispatchMessageW(&msg);
    }
    let _ = ReleaseCapture();
    let _ = DestroyWindow(hwnd);
    let Some(region) = state.selected else { return Ok(None); };
    let mut pixels = Vec::with_capacity(region.width as usize * region.height as usize * 4);
    let source = state.original.pixels();
    for row in region.y..region.y + region.height {
        let start = (row as usize * width as usize + region.x as usize) * 4;
        pixels.extend_from_slice(&source[start..start + region.width as usize * 4]);
    }
    for pixel in pixels.chunks_exact_mut(4) { pixel[3] = 255; }
    Ok(Some(Image { width: region.width, height: region.height, pixels }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an interactive Windows desktop; shows only synthetic probe windows"]
    fn capture_hide_leaves_no_composited_window_pixels() {
        unsafe extern "system" fn probe_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            DefWindowProcW(hwnd, message, w, l)
        }
        unsafe {
            struct RestoreDpi(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT);
            impl Drop for RestoreDpi {
                fn drop(&mut self) { unsafe { SetThreadDpiAwarenessContext(self.0); } }
            }
            let _dpi = RestoreDpi(SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2));
            struct ProbeWindow(HWND);
            impl Drop for ProbeWindow {
                fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.0); } }
            }
            let background_class = w!("DuuinkCaptureHideBackgroundTest");
            let foreground_class = w!("DuuinkCaptureHideForegroundTest");
            for (class, brush) in [(background_class, BLACK_BRUSH), (foreground_class, WHITE_BRUSH)] {
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(probe_proc), lpszClassName: class,
                    hbrBackground: HBRUSH(GetStockObject(brush).0), ..Default::default() });
            }
            let background = ProbeWindow(CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                background_class, w!("capture background probe"), WS_POPUP,
                100, 100, 400, 300, None, None, None, None).unwrap());
            let foreground = ProbeWindow(CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                foreground_class, w!("capture hide probe"), WS_OVERLAPPEDWINDOW,
                180, 140, 220, 190, None, None, None, None).unwrap());
            let _ = ShowWindow(background.0, SW_SHOWNOACTIVATE);
            let _ = UpdateWindow(background.0);
            for _ in 0..8 {
                let _ = ShowWindow(foreground.0, SW_SHOWNOACTIVATE);
                let _ = UpdateWindow(foreground.0);
                std::thread::sleep(std::time::Duration::from_millis(300));
                DwmFlush().unwrap();
                let screen = GetDC(None);
                let visible = GetPixel(screen, 280, 240);
                ReleaseDC(None, screen);
                assert_eq!(visible, COLORREF(0xffffff), "probe must be visible before hiding");

                hide_without_transition(foreground.0, false, || {
                    let _ = ShowWindow(foreground.0, SW_HIDE);
                    Ok(())
                }).unwrap();
                // These points cover both the window body and its shadow, on our black background.
                let screen = GetDC(None);
                let pixels: Vec<_> = [130, 175, 210, 280, 395, 420].into_iter()
                    .flat_map(|x| [130, 180, 240, 315, 340].map(|y| GetPixel(screen, x, y))).collect();
                ReleaseDC(None, screen);
                assert!(pixels.iter().all(|pixel| *pixel == COLORREF(0)), "residual window pixels: {pixels:?}");
                assert!(!IsWindowVisible(foreground.0).as_bool());
            }
        }
    }

    #[test]
    fn enlargement_interpolates_and_preserves_opaque_alpha() {
        let image = enlarge(&Image { width: 2, height: 1, pixels: vec![0, 0, 0, 255, 200, 200, 200, 255] });
        assert_eq!((image.width, image.height), (4, 2));
        assert_eq!(&image.pixels[..12], &[0, 0, 0, 255, 100, 100, 100, 255, 200, 200, 200, 255]);
    }
    #[test]
    fn region_handles_reverse_drag_edges_and_accidental_clicks() {
        assert_eq!(selection(POINT { x: 80, y: 70 }, POINT { x: -20, y: 10 }, 100, 80), Some(Region { x: 0, y: 10, width: 80, height: 60 }));
        assert_eq!(selection(POINT { x: 10, y: 20 }, POINT { x: 200, y: 120 }, 100, 80), Some(Region { x: 10, y: 20, width: 90, height: 60 }));
        assert!(selection(POINT { x: 10, y: 10 }, POINT { x: 11, y: 11 }, 100, 80).is_none());
    }
    #[test]
    fn native_overlay_accepts_drag_and_escape_without_showing_a_window() {
        unsafe {
            let class = w!("DuuinkScreenshotTest");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: class, ..Default::default() });
            let mut state = Box::new(Overlay { original: Dib::new(100, 80).unwrap(), dimmed: Dib::new(100, 80).unwrap(),
                frame: Dib::new(100, 80).unwrap(), border_pen: Pen::solid(2, COLORREF(0x00df9a56)), start: None, end: POINT::default(), selected: None, done: false });
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class, w!("test"), WS_POPUP, 0, 0, 100, 80,
                None, None, None, Some((&mut *state as *mut Overlay).cast())).unwrap();
            SendMessageW(hwnd, WM_LBUTTONDOWN, Some(WPARAM(0)), Some(LPARAM(10 | (20 << 16))));
            SendMessageW(hwnd, WM_LBUTTONUP, Some(WPARAM(0)), Some(LPARAM(90 | (70 << 16))));
            assert_eq!(state.selected, Some(Region { x: 10, y: 20, width: 80, height: 50 }));
            assert!(state.done);
            state.done = false; state.selected = None;
            SendMessageW(hwnd, WM_KEYDOWN, Some(WPARAM(27)), Some(LPARAM(0)));
            assert!(state.done);
            assert!(state.selected.is_none());
            DestroyWindow(hwnd).unwrap();
        }
    }
    #[test]
    fn buffered_redraw_clears_old_selection_without_changing_capture_pixels() {
        unsafe {
            let class = w!("DuuinkScreenshotPaintTest");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: class, ..Default::default() });
            let mut state = Box::new(Overlay { original: Dib::new(640, 240).unwrap(), dimmed: Dib::new(640, 240).unwrap(),
                frame: Dib::new(640, 240).unwrap(), border_pen: Pen::solid(2, COLORREF(0x00df9a56)), start: Some(POINT { x: 10, y: 20 }),
                end: POINT { x: 400, y: 140 }, selected: None, done: false });
            PatBlt(state.original.dc, 0, 0, 640, 240, WHITENESS).unwrap();
            PatBlt(state.dimmed.dc, 0, 0, 640, 240, BLACKNESS).unwrap();
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class, w!("paint test"), WS_POPUP, 0, 0, 640, 240,
                None, None, None, Some((&mut *state as *mut Overlay).cast())).unwrap();
            SendMessageW(hwnd, WM_PAINT, None, None);
            assert_eq!(GetPixel(state.frame.dc, 200, 60), COLORREF(0xffffff));
            assert_eq!(GetPixel(state.frame.dc, 500, 60), COLORREF(0));
            for _ in 0..100 {
                for end in [POINT { x: 90, y: 70 }, POINT { x: 400, y: 140 }] {
                    state.end = end;
                    SendMessageW(hwnd, WM_PAINT, None, None);
                    assert_eq!(GetPixel(state.frame.dc, 80, 60), COLORREF(0xffffff));
                    assert_eq!(GetPixel(state.frame.dc, 200, 60), COLORREF(if end.x == 90 { 0 } else { 0xffffff }));
                }
            }
            state.start = None;
            SendMessageW(hwnd, WM_PAINT, None, None);
            assert_eq!(GetPixel(state.frame.dc, 80, 60), COLORREF(0));
            assert_eq!(GetPixel(state.frame.dc, 10, 60), COLORREF(0));
            assert_eq!(GetPixel(state.original.dc, 200, 60), COLORREF(0xffffff));
            assert_eq!(GetPixel(state.dimmed.dc, 200, 60), COLORREF(0));
            DestroyWindow(hwnd).unwrap();
        }
    }
}
