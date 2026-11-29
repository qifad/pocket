//! PaddleOCR (PP-OCRv5 mobile, ONNX) — optional, more accurate engine, especially for Chinese.
//!
//! Models (~21 MB) are downloaded on request from RapidOCR's official ModelScope repository,
//! verified against pinned SHA-256 hashes, and loaded once on first use.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, OnceLock,
    },
};

use image::{imageops::FilterType, DynamicImage, RgbaImage};
use paddle_ocr_rs::ocr_lite::OcrLite;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::{engine, text::{tidy_line, Line}};

pub const MODEL_DIR: &str = "models/ppocr-v5-mobile";
const BASE: &str = "https://www.modelscope.cn/models/RapidAI/RapidOCR/resolve/v3.10.0/onnx";
/// (local name, remote path, sha256, size)
const FILES: &[(&str, &str, &str, u64)] = &[
    ("det.onnx", "PP-OCRv5/det/ch_PP-OCRv5_det_mobile.onnx", "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae", 4_819_576),
    ("rec.onnx", "PP-OCRv5/rec/ch_PP-OCRv5_rec_mobile.onnx", "5825fc7ebf84ae7a412be049820b4d86d77620f204a041697b0494669b1742c5", 16_631_306),
    ("cls.onnx", "PP-OCRv4/cls/ch_ppocr_mobile_v2.0_cls_mobile.onnx", "e47acedf663230f8863ff1ab0e64dd2d82b838fceb5957146dab185a89d6215c", 585_532),
];
const USER_AGENT: &str = concat!("Pocket/", env!("CARGO_PKG_VERSION"));
/// Glyphs smaller than this are upscaled before detection (measured best on the sample set).
const TARGET_GLYPH: f32 = 18.0;

pub fn total_size() -> u64 {
    FILES.iter().map(|f| f.3).sum()
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    /// "missing" | "downloading" | "ready"
    pub state: &'static str,
    pub received: u64,
    pub total: u64,
    pub error: Option<String>,
}

static DOWNLOADING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
static RECEIVED: AtomicU64 = AtomicU64::new(0);
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

fn engine_slot() -> &'static Mutex<Option<OcrLite>> {
    static E: OnceLock<Mutex<Option<OcrLite>>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(None))
}

pub fn installed(dir: &Path) -> bool {
    FILES.iter().all(|(name, _, _, size)| fs::metadata(dir.join(name)).map(|m| m.len() == *size).unwrap_or(false))
}

pub fn status(dir: &Path) -> ModelStatus {
    let downloading = DOWNLOADING.load(Ordering::Relaxed);
    ModelStatus {
        state: if downloading { "downloading" } else if installed(dir) { "ready" } else { "missing" },
        received: RECEIVED.load(Ordering::Relaxed),
        total: total_size(),
        error: LAST_ERROR.lock().unwrap().clone(),
    }
}

fn sha256_file(p: &Path) -> std::io::Result<String> {
    let mut h = Sha256::new();
    let mut f = fs::File::open(p)?;
    std::io::copy(&mut f, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}

/// Download (or repair) the model files. `progress` is called with the bytes received so far.
pub async fn download(dir: PathBuf, progress: impl Fn(u64) + Send) -> Result<(), String> {
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        return Err("正在下载中".into());
    }
    CANCEL.store(false, Ordering::Relaxed);
    RECEIVED.store(0, Ordering::Relaxed);
    *LAST_ERROR.lock().unwrap() = None;
    let result = download_inner(&dir, &progress).await;
    DOWNLOADING.store(false, Ordering::SeqCst);
    if let Err(e) = &result {
        *LAST_ERROR.lock().unwrap() = Some(e.clone());
    }
    result
}

/// Short, readable reason (reqwest's message embeds the signed CDN URL).
fn download_error(name: &str, e: &reqwest::Error) -> String {
    let why = match e.status() {
        Some(s) => format!("服务器返回 {}", s.as_u16()),
        None if e.is_timeout() => "连接超时".into(),
        None if e.is_connect() => "无法连接服务器，请检查网络或代理".into(),
        None => { let mut s = e.to_string(); if let Some(u) = e.url() { s = s.replace(&format!(" for url ({u})"), ""); } s }
    };
    format!("下载 {name} 失败：{why}")
}

async fn download_inner(dir: &Path, progress: &(impl Fn(u64) + Send)) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // ModelScope's CDN answers 403 to requests without a User-Agent.
    let client = reqwest::Client::builder().user_agent(USER_AGENT).build().map_err(|e| e.to_string())?;
    let mut done_before = 0u64;
    for (name, remote, sha, size) in FILES {
        let target = dir.join(name);
        // Keep files that are already complete and correct.
        if fs::metadata(&target).map(|m| m.len() == *size).unwrap_or(false) && sha256_file(&target).map(|h| h == *sha).unwrap_or(false) {
            done_before += size;
            RECEIVED.store(done_before, Ordering::Relaxed);
            progress(done_before);
            continue;
        }
        let part = dir.join(format!("{name}.part"));
        let mut resp = client
            .get(format!("{BASE}/{remote}"))
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| download_error(name, &e))?;
        let mut f = fs::File::create(&part).map_err(|e| e.to_string())?;
        let mut got = 0u64;
        while let Some(chunk) = resp.chunk().await.map_err(|e| format!("下载 {name} 中断：{e}"))? {
            if CANCEL.load(Ordering::Relaxed) {
                drop(f);
                let _ = fs::remove_file(&part);
                return Err("已取消下载".into());
            }
            f.write_all(&chunk).map_err(|e| e.to_string())?;
            got += chunk.len() as u64;
            RECEIVED.store(done_before + got, Ordering::Relaxed);
            progress(done_before + got);
        }
        drop(f);
        let actual = sha256_file(&part).map_err(|e| e.to_string())?;
        if actual != *sha {
            let _ = fs::remove_file(&part);
            return Err(format!("{name} 校验失败（文件可能不完整），请重试"));
        }
        fs::rename(&part, &target).map_err(|e| e.to_string())?;
        done_before += size;
    }
    Ok(())
}

pub fn cancel() {
    CANCEL.store(true, Ordering::Relaxed);
}

/// Unload the engine and delete the model files.
pub fn remove(dir: &Path) -> Result<(), String> {
    if DOWNLOADING.load(Ordering::Relaxed) {
        return Err("正在下载，请先取消".into());
    }
    *engine_slot().lock().unwrap() = None;
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| format!("删除失败：{e}"))?;
    }
    Ok(())
}

/// Blocks of text on the same visual line are joined (with a space between Latin words).
fn group_lines(mut blocks: Vec<Line>) -> Vec<Line> {
    blocks.sort_by(|a, b| (a.y + a.h / 2.0).partial_cmp(&(b.y + b.h / 2.0)).unwrap_or(std::cmp::Ordering::Equal));
    let mut lines: Vec<Vec<Line>> = Vec::new();
    for b in blocks {
        let c = b.y + b.h / 2.0;
        match lines.last_mut() {
            Some(l) if {
                let last = &l[0];
                (c - (last.y + last.h / 2.0)).abs() < last.h.min(b.h) * 0.5
            } => l.push(b),
            _ => lines.push(vec![b]),
        }
    }
    lines
        .into_iter()
        .map(|mut l| {
            l.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
            let mut text = String::new();
            for part in &l {
                let needs_space = text.chars().last().is_some_and(|c| c.is_ascii_alphanumeric())
                    && part.text.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
                if needs_space {
                    text.push(' ');
                }
                text.push_str(&part.text);
            }
            let x = l.iter().map(|p| p.x).fold(f32::MAX, f32::min);
            let y = l.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            let x1 = l.iter().map(|p| p.x + p.w).fold(f32::MIN, f32::max);
            let y1 = l.iter().map(|p| p.y + p.h).fold(f32::MIN, f32::max);
            Line { text: tidy_line(&text), x, y, w: x1 - x, h: y1 - y }
        })
        .filter(|l| !l.text.is_empty())
        .collect()
}

pub fn recognize(dir: &Path, img: &RgbaImage) -> Result<Vec<Line>, String> {
    if !installed(dir) {
        return Err("PaddleOCR 模型还没有下载".into());
    }
    let mut slot = engine_slot().lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        let mut ocr = OcrLite::new();
        let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
        ocr.init_models(&p("det.onnx"), &p("cls.onnx"), &p("rec.onnx"), 4).map_err(|e| format!("加载 PaddleOCR 模型失败：{e}"))?;
        *slot = Some(ocr);
    }
    let ocr = slot.as_mut().unwrap();

    let scale = engine::text_height(img).map(|g| (TARGET_GLYPH / g).clamp(1.0, 3.0)).unwrap_or(1.0);
    let rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
    let rgb = if scale > 1.01 {
        image::imageops::resize(&rgb, (rgb.width() as f32 * scale) as u32, (rgb.height() as f32 * scale) as u32, FilterType::CatmullRom)
    } else {
        rgb
    };
    let res = ocr.detect(&rgb, 50, 2048, 0.5, 0.3, 1.6, false, false).map_err(|e| format!("PaddleOCR 识别失败：{e}"))?;
    let blocks = res
        .text_blocks
        .into_iter()
        .filter(|b| !b.text.trim().is_empty())
        .map(|b| {
            let xs = b.box_points.iter().map(|p| p.x as f32);
            let ys = b.box_points.iter().map(|p| p.y as f32);
            let (x0, x1) = xs.clone().fold((f32::MAX, f32::MIN), |(a, z), v| (a.min(v), z.max(v)));
            let (y0, y1) = ys.fold((f32::MAX, f32::MIN), |(a, z), v| (a.min(v), z.max(v)));
            Line { text: b.text, x: x0 / scale, y: y0 / scale, w: (x1 - x0) / scale, h: (y1 - y0) / scale }
        })
        .collect();
    Ok(group_lines(blocks))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(text: &str, x: f32, y: f32) -> Line {
        Line { text: text.into(), x, y, w: 50.0, h: 20.0 }
    }

    #[test]
    fn groups_blocks_into_reading_order() {
        let lines = group_lines(vec![b("世界", 120.0, 2.0), b("Hello", 0.0, 40.0), b("你好", 0.0, 0.0), b("world", 60.0, 41.0)]);
        let t: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(t, ["你好世界", "Hello world"]);
    }

    /// Real download of all three models into a temp folder (network; run on demand).
    #[test]
    #[ignore]
    fn download_from_modelscope() {
        let dir = std::env::temp_dir().join(format!("pocket-model-dl-{}", std::process::id()));
        tauri::async_runtime::block_on(download(dir.clone(), |_| {})).unwrap();
        assert_eq!(status(&dir).state, "ready");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn total_size_matches_files() {
        assert_eq!(total_size(), 4_819_576 + 16_631_306 + 585_532);
    }

    /// Accuracy on tests/ocr-samples with the downloaded models (skipped when not installed).
    /// Run: cargo test --lib paddle_samples -- --ignored --nocapture
    #[test]
    #[ignore]
    fn paddle_samples() {
        let dir = PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.local.pocket").join(MODEL_DIR);
        if !installed(&dir) {
            eprintln!("models not installed, skipping");
            return;
        }
        let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ocr-samples");
        let mut paths: Vec<_> = fs::read_dir(&samples).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "png")).collect();
        paths.sort();
        let mut total = 0.0;
        for p in &paths {
            let truth = fs::read_to_string(p.with_extension("txt")).unwrap();
            let img = image::open(p).unwrap().to_rgba8();
            let got: String = recognize(&dir, &img).unwrap().iter().map(|l| l.text.clone()).collect();
            let a = 1.0 - engine::text_distance(&got, &truth) as f64 / truth.chars().filter(|c| !c.is_whitespace()).count() as f64;
            total += a;
            println!("{:<26}{:>7.1}%", p.file_stem().unwrap().to_string_lossy(), a * 100.0);
        }
        println!("{:<26}{:>7.1}%", "AVERAGE", total / paths.len() as f64 * 100.0);
    }
}
