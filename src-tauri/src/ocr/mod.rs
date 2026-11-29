//! Screenshot → select → OCR → translate.
//!
//! The screen under the mouse is captured *before* anything is shown, then displayed frozen in
//! a full-screen "capture" window where the user drags a selection. Recognition runs on the
//! frozen pixels, so what was selected is exactly what gets read.

pub mod commands;
mod engine;
pub mod paddle;
pub mod shot;
pub mod text;
mod translate;

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{atomic::{AtomicBool, AtomicU32, Ordering}, Mutex},
    thread,
};

use image::{codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder}, ExtendedColorType, ImageEncoder, RgbaImage};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};

use crate::{state::{now_ms, AppState}, windows};

pub const CAPTURE: &str = "capture";
const MAX_HISTORY: i64 = 300;

struct Frame {
    img: RgbaImage,
    /// Monitor origin in physical screen coordinates.
    x: i32,
    y: i32,
}

pub struct OcrState {
    frame: Mutex<Option<Frame>>,
    active: AtomicBool,
    pins: Mutex<HashMap<String, String>>,
    pin_seq: AtomicU32,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct CaptureStart {
    src: String,
    width: u32,
    height: u32,
    /// "ocr" (select → recognise) or "shot" (select → copy/save/pin).
    mode: String,
    /// Visible windows (topmost first) for snapping the selection.
    windows: Vec<shot::WinRect>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrResult {
    pub id: i64,
    pub lines: Vec<text::Line>,
    pub raw: String,
    pub merged: String,
    pub lang: String,
    pub image: String,
    /// Display name of the recogniser that produced the text.
    pub engine: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: i64,
    pub image: Option<String>,
    pub width: i64,
    pub height: i64,
    pub text: String,
    pub translation: Option<String>,
    pub from_lang: Option<String>,
    pub to_lang: Option<String>,
    pub created_at: i64,
}

pub fn init(app: &AppHandle) {
    app.manage(OcrState { frame: Mutex::new(None), active: AtomicBool::new(false), pins: Mutex::new(HashMap::new()), pin_seq: AtomicU32::new(0) });
}

fn dir(app: &AppHandle, sub: &str) -> PathBuf {
    app.state::<AppState>().clips_dir().join(sub)
}

fn save_png(img: &RgbaImage, path: &PathBuf) -> Result<(), String> {
    let f = fs::File::create(path).map_err(|e| e.to_string())?;
    PngEncoder::new_with_quality(std::io::BufWriter::new(f), CompressionType::Fast, PngFilter::NoFilter)
        .write_image(img.as_raw(), img.width(), img.height(), ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())
}

fn cursor() -> (i32, i32) {
    use ::windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// Shortcut pressed: freeze the screen under the mouse and open the selection overlay.
/// `mode` is "ocr" or "shot".
pub fn start_capture(app: &AppHandle, mode: &str) {
    let mode = if mode == "shot" { "shot" } else { "ocr" }.to_string();
    let st = app.state::<OcrState>();
    if st.active.swap(true, Ordering::SeqCst) {
        if let Some(w) = app.get_webview_window(CAPTURE) {
            let _ = w.set_focus();
        }
        return;
    }
    windows::hide_launcher(app);
    let app = app.clone();
    thread::spawn(move || {
        if let Err(e) = capture(&app, mode) {
            eprintln!("[pocket] capture failed: {e}");
            app.state::<OcrState>().active.store(false, Ordering::SeqCst);
        }
    });
}

fn capture(app: &AppHandle, mode: String) -> Result<(), String> {
    let (cx, cy) = cursor();
    let mon = xcap::Monitor::from_point(cx, cy)
        .or_else(|_| xcap::Monitor::all().map_err(|e| e.to_string())?.into_iter().find(|m| m.is_primary().unwrap_or(false)).ok_or("no monitor".into()))
        .map_err(|e: String| e)?;
    let img = mon.capture_image().map_err(|e| format!("截屏失败：{e}"))?;
    let (x, y) = (mon.x().unwrap_or(0), mon.y().unwrap_or(0));
    let (w, h) = img.dimensions();
    let windows = shot::window_rects(x, y, w as i32, h as i32);

    let d = dir(app, "capture");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    // Unique name per capture so the webview never shows a cached older frame.
    let path = d.join(format!("frame-{}.png", now_ms()));
    save_png(&img, &path)?;
    *app.state::<OcrState>().frame.lock().unwrap() = Some(Frame { img, x, y });

    let win = app.get_webview_window(CAPTURE).ok_or("capture window missing")?;
    let _ = win.set_position(PhysicalPosition::new(x, y));
    let _ = win.set_size(PhysicalSize::new(w, h));
    // The page loads the frame, then calls `capture_show` so the overlay never flashes an old image.
    let _ = win.emit_to(CAPTURE, "capture-start", CaptureStart { src: path.to_string_lossy().into_owned(), width: w, height: h, mode, windows });
    Ok(())
}

pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(CAPTURE) {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn close(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(CAPTURE) {
        let _ = w.hide();
    }
    let st = app.state::<OcrState>();
    *st.frame.lock().unwrap() = None;
    st.active.store(false, Ordering::SeqCst);
}

/// OCR the selected rectangle (physical pixels within the captured frame) and save it to history.
pub fn recognize(app: &AppHandle, x: u32, y: u32, w: u32, h: u32) -> Result<OcrResult, String> {
    let crop = {
        let st = app.state::<OcrState>();
        let guard = st.frame.lock().unwrap();
        let f = guard.as_ref().ok_or("截图已失效，请重新截图")?;
        let (fw, fh) = f.img.dimensions();
        let x = x.min(fw.saturating_sub(1));
        let y = y.min(fh.saturating_sub(1));
        let w = w.clamp(1, fw - x);
        let h = h.clamp(1, fh - y);
        image::imageops::crop_imm(&f.img, x, y, w, h).to_image()
    };
    let use_paddle = app.state::<AppState>().settings().ocr_engine == "paddle";
    let model_dir = app.state::<AppState>().data_dir.join(paddle::MODEL_DIR);
    let (rec, engine_name) = if use_paddle && paddle::installed(&model_dir) {
        let lines = paddle::recognize(&model_dir, &crop)?;
        (engine::Recognized { lines, lang: String::new() }, "PaddleOCR")
    } else {
        (engine::recognize(&crop)?, "Windows OCR")
    };
    let raw = text::raw_text(&rec.lines);
    let merged = text::merged_text(&rec.lines);

    let d = dir(app, "ocr");
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let path = d.join(format!("{}.png", now_ms()));
    save_png(&crop, &path)?;
    let image = path.to_string_lossy().into_owned();
    let now = now_ms() as i64;
    let st = app.state::<AppState>();
    let db = &st.db;
    let id = db.with(|c| {
        c.execute(
            "INSERT INTO ocr_history (image, width, height, text, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![image, crop.width(), crop.height(), merged, now],
        )?;
        Ok(c.last_insert_rowid())
    })?;
    prune_history(app);
    let _ = app.emit("ocr-history-changed", ());
    Ok(OcrResult { id, lines: rec.lines, raw, merged, lang: rec.lang, image, engine: engine_name.into() })
}

fn prune_history(app: &AppHandle) {
    let st = app.state::<AppState>();
    let db = &st.db;
    let old: Vec<(i64, Option<String>)> = db
        .with(|c| {
            c.prepare("SELECT id, image FROM ocr_history ORDER BY created_at DESC LIMIT -1 OFFSET ?1")?
                .query_map([MAX_HISTORY], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
        .unwrap_or_default();
    for (id, img) in old {
        let _ = db.with(|c| c.execute("DELETE FROM ocr_history WHERE id = ?1", [id]));
        if let Some(p) = img {
            let _ = fs::remove_file(p);
        }
    }
}

pub fn languages() -> Vec<String> {
    engine::languages()
}

pub use translate::{translate, Translation};

/// Show a cropped image as an always-on-top window at the given physical screen rect.
pub fn pin(app: &AppHandle, image: String, x: i32, y: i32, w: u32, h: u32) -> Result<(), String> {
    let st = app.state::<OcrState>();
    let label = format!("pin-{}", st.pin_seq.fetch_add(1, Ordering::Relaxed));
    st.pins.lock().unwrap().insert(label.clone(), image);
    let win = tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::App("pin.html".into()))
        .title("Pocket 钉图")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .build()
        .map_err(|e| format!("无法创建钉图窗口：{e}"))?;
    let _ = win.set_size(PhysicalSize::new(w.max(24), h.max(24)));
    let _ = win.set_position(PhysicalPosition::new(x, y));
    Ok(())
}

pub fn pin_src(app: &AppHandle, label: &str) -> Option<String> {
    app.state::<OcrState>().pins.lock().unwrap().get(label).cloned()
}

/// Monitor origin of the current frame, so the page can turn selections into screen coordinates.
pub fn frame_origin(app: &AppHandle) -> Option<(i32, i32)> {
    app.state::<OcrState>().frame.lock().unwrap().as_ref().map(|f| (f.x, f.y))
}
