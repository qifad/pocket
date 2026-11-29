//! Windows clipboard integration:
//! - a hidden message-only window receives WM_CLIPBOARDUPDATE (event driven, no polling);
//! - a foreground WinEvent hook remembers the last non-Pocket window, so "paste" can
//!   return focus there and send Ctrl+V.

use std::{
    path::Path,
    sync::{
        atomic::{AtomicIsize, Ordering},
        OnceLock,
    },
    thread,
    time::Duration,
};

use clipboard_win::{formats, raw, Clipboard};
use tauri::{AppHandle, Emitter, Manager};
use windows::{
    core::{w, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            DataExchange::AddClipboardFormatListener,
            LibraryLoader::GetModuleHandleW,
            Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Accessibility::{SetWinEventHook, HWINEVENTHOOK},
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LEFT,
                VK_LMENU, VK_MENU, VK_RMENU, VK_V,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, RegisterClassW,
                SetForegroundWindow, TranslateMessage, EVENT_SYSTEM_FOREGROUND, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE,
                WINEVENT_OUTOFCONTEXT, WM_CLIPBOARDUPDATE, WNDCLASSW,
            },
        },
    },
};

use crate::{
    clips::{self, Captured, Clip},
    state::{now_ms, AppState},
};

static APP: OnceLock<AppHandle> = OnceLock::new();
static LAST_EXTERNAL: AtomicIsize = AtomicIsize::new(0);

pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    thread::Builder::new()
        .name("clipboard-watch".into())
        .spawn(|| {
            if let Err(e) = unsafe { run_loop() } {
                eprintln!("[pocket] clipboard watcher stopped: {e}");
            }
        })
        .ok();
}

unsafe fn run_loop() -> windows::core::Result<()> {
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        let class = w!("PocketClipboardWatcher");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0), class, w!("Pocket clipboard"), WINDOW_STYLE(0),
            0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hinst.into()), None,
        )?;
        AddClipboardFormatListener(hwnd)?;
        let _hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        if let Some(app) = APP.get() {
            on_clipboard_update(app);
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    if !hwnd.is_invalid() && window_pid(hwnd) != std::process::id() {
        LAST_EXTERNAL.store(hwnd.0 as isize, Ordering::Relaxed);
    }
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

fn process_name(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned())
    }
}

/// Executable name (without .exe) of the window the user is working in.
fn foreground_app() -> Option<String> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        return None;
    }
    let pid = window_pid(hwnd);
    if pid == std::process::id() {
        return Some("Pocket".into());
    }
    process_name(pid)
}

/// Read the clipboard, honouring the privacy markers password managers set.
fn capture() -> Option<Captured> {
    let _clip = Clipboard::new_attempts(10).ok()?;
    for name in ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"] {
        if raw::register_format(name).is_some_and(|f| raw::is_format_avail(f.get())) {
            return None;
        }
    }
    if let Some(f) = raw::register_format("CanIncludeInClipboardHistory") {
        if raw::is_format_avail(f.get()) {
            let mut v = Vec::new();
            if raw::get_vec(f.get(), &mut v).is_ok() && v.len() >= 4 && v[..4] == [0, 0, 0, 0] {
                return None;
            }
        }
    }
    if raw::is_format_avail(formats::CF_HDROP) {
        let mut files = Vec::new();
        if raw::get_file_list(&mut files).is_ok() && !files.is_empty() {
            return Some(Captured::Files(files));
        }
    }
    // Prefer text over a bitmap: Office/browsers put both on the clipboard for a text copy.
    if raw::is_format_avail(formats::CF_UNICODETEXT) {
        let mut v = Vec::new();
        if raw::get_string(&mut v).is_ok() {
            if let Ok(s) = String::from_utf8(v) {
                return Some(Captured::Text(s));
            }
        }
    }
    if raw::is_format_avail(formats::CF_BITMAP) || raw::is_format_avail(formats::CF_DIB) {
        let mut v = Vec::new();
        if raw::get_bitmap(&mut v).is_ok() && !v.is_empty() {
            return Some(Captured::Image(v));
        }
    }
    None
}

fn on_clipboard_update(app: &AppHandle) {
    let state = app.state::<AppState>();
    let s = state.settings().clone();
    if s.clipboard_paused {
        return;
    }
    let source = foreground_app();
    if let Some(src) = &source {
        if s.clipboard_ignore_apps.iter().any(|a| a.eq_ignore_ascii_case(src)) {
            return;
        }
    }
    // Many programs write the clipboard and immediately read it back (or add more formats).
    // Opening it at that exact moment makes their call fail, so give the writer a moment first.
    thread::sleep(Duration::from_millis(40));
    // `capture` closes the clipboard before we do any slow work (image encoding).
    let Some(cap) = capture() else { return };
    match clips::record(&state.db, &state.clips_dir(), cap, source, &s, now_ms() as i64) {
        Ok(Some(_)) => {
            let _ = app.emit("clips-changed", ());
        }
        Ok(None) => {}
        Err(e) => eprintln!("[pocket] failed to record clipboard: {e}"),
    }
}

/// Put a history entry back on the clipboard.
pub fn write_clip(c: &Clip) -> Result<(), String> {
    let r = match c.kind.as_str() {
        "files" => {
            let paths: Vec<&str> = c.text.as_deref().unwrap_or_default().lines().collect();
            Clipboard::new_attempts(10).and_then(|_c| raw::set_file_list(&paths))
        }
        "image" => {
            let bmp = clips::image_as_bmp(c.image.as_deref().ok_or("图片已丢失")?)?;
            clipboard_win::set_clipboard(formats::Bitmap, bmp)
        }
        _ => clipboard_win::set_clipboard_string(c.text.as_deref().unwrap_or_default()),
    };
    r.map_err(|e| format!("写入剪贴板失败：{e}"))
}

/// Put a PNG file on the clipboard as a bitmap.
pub fn write_image_file(path: &str) -> Result<(), String> {
    let bmp = clips::image_as_bmp(path)?;
    clipboard_win::set_clipboard(formats::Bitmap, bmp).map_err(|e| format!("写入剪贴板失败：{e}"))
}

pub fn write_text(text: &str) -> Result<(), String> {
    clipboard_win::set_clipboard_string(text).map_err(|e| format!("写入剪贴板失败：{e}"))
}

pub fn read_text() -> Option<String> {
    clipboard_win::get_clipboard_string().ok()
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() },
        },
    }
}

/// Return focus to the window the user was in before Pocket, then press Ctrl+V
/// (and Left `cursor_back` times to place the caret for snippets with {cursor}).
pub fn paste_into_previous(cursor_back: usize) {
    let prev = LAST_EXTERNAL.load(Ordering::Relaxed);
    if prev != 0 {
        unsafe {
            let _ = SetForegroundWindow(HWND(prev as *mut _));
        }
    }
    thread::sleep(Duration::from_millis(120));
    // An Alt still held from Alt+Space would turn Ctrl+V into Ctrl+Alt+V. Only release keys that
    // are actually down: a stray Alt-up can open the target app's menu bar.
    let mut inputs = Vec::new();
    for vk in [VK_MENU, VK_LMENU, VK_RMENU] {
        if unsafe { GetAsyncKeyState(vk.0 as i32) } as u16 & 0x8000 != 0 {
            inputs.push(key(vk, true));
        }
    }
    inputs.extend([key(VK_CONTROL, false), key(VK_V, false), key(VK_V, true), key(VK_CONTROL, true)]);
    for _ in 0..cursor_back.min(500) {
        inputs.extend([key(VK_LEFT, false), key(VK_LEFT, true)]);
    }
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}
