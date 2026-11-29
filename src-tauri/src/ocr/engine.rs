//! Windows' built-in OCR (Windows.Media.Ocr): offline, uses the installed OCR language packs.
//!
//! Screen text is small, anti-aliased and often light-on-dark, which Windows OCR reads poorly.
//! Before recognising, the crop is normalised to what the recogniser handles best:
//! dark text on a light background, grayscale, glyphs about `target_h` pixels tall, with a margin.

use image::{imageops::FilterType, DynamicImage, GrayImage, Luma, RgbaImage};
use windows::{
    core::HSTRING,
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
};

use super::text::{cjk_ratio, is_latin_line, prefer_latin, tidy_line, Line};

pub fn languages() -> Vec<String> {
    OcrEngine::AvailableRecognizerLanguages()
        .map(|v| v.into_iter().filter_map(|l| l.LanguageTag().ok().map(|t| t.to_string())).collect())
        .unwrap_or_default()
}

fn engine_for(tag: &str) -> Option<OcrEngine> {
    let lang = Language::CreateLanguage(&HSTRING::from(tag)).ok()?;
    if OcrEngine::IsLanguageSupported(&lang).ok()? { OcrEngine::TryCreateFromLanguage(&lang).ok() } else { None }
}

/// Preprocessing knobs (see the `ocr_experiment` test for how the defaults were chosen).
#[derive(Clone, Copy, Debug)]
pub struct Prep {
    /// Invert light-on-dark crops so text is dark on light.
    pub invert_dark: bool,
    /// Feed a grayscale image instead of colour.
    pub gray: bool,
    /// Scale so that glyphs are about this tall (px). 0 = old size-based rule.
    pub target_h: f32,
    /// Margin added around the crop (px, after scaling).
    pub pad: u32,
}

impl Default for Prep {
    fn default() -> Self {
        // 27px glyphs: best on the sample set (real 73.6% -> 90.6%, average 94.5% -> 97.1%).
        Self { invert_dark: true, gray: true, target_h: 27.0, pad: 24 }
    }
}

/// The pipeline before preprocessing existed, kept for comparison in the experiment.
#[cfg(test)]
pub const LEGACY: Prep = Prep { invert_dark: false, gray: false, target_h: 0.0, pad: 0 };

fn border_mean(g: &GrayImage) -> f32 {
    let (w, h) = g.dimensions();
    let (mut sum, mut n) = (0f64, 0u64);
    for (x, y, p) in g.enumerate_pixels() {
        if x < 2 || y < 2 || x + 2 >= w || y + 2 >= h {
            sum += p[0] as f64;
            n += 1;
        }
    }
    if n == 0 { 255.0 } else { (sum / n as f64) as f32 }
}

fn otsu(g: &GrayImage) -> u8 {
    let mut hist = [0u64; 256];
    for p in g.pixels() {
        hist[p[0] as usize] += 1;
    }
    let total: u64 = hist.iter().sum();
    let sum_all: f64 = hist.iter().enumerate().map(|(i, c)| i as f64 * *c as f64).sum();
    let (mut w_b, mut sum_b, mut best, mut thr) = (0u64, 0f64, 0f64, 127u8);
    for t in 0..256 {
        w_b += hist[t];
        if w_b == 0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0 {
            break;
        }
        sum_b += t as f64 * hist[t] as f64;
        let (m_b, m_f) = (sum_b / w_b as f64, (sum_all - sum_b) / w_f as f64);
        let between = w_b as f64 * w_f as f64 * (m_b - m_f).powi(2);
        if between > best {
            best = between;
            thr = t as u8;
        }
    }
    thr
}

/// Median height of text lines (dark ink on light), from the row-ink profile.
fn glyph_height(g: &GrayImage) -> Option<f32> {
    let thr = otsu(g);
    let (w, h) = g.dimensions();
    let min_ink = (w / 200).max(1);
    let mut runs = Vec::new();
    let mut run = 0u32;
    for y in 0..h {
        let ink = (0..w).filter(|&x| g.get_pixel(x, y)[0] <= thr).count() as u32;
        if ink >= min_ink {
            run += 1;
        } else if run > 0 {
            runs.push(run);
            run = 0;
        }
    }
    if run > 0 {
        runs.push(run);
    }
    runs.retain(|&r| r >= 4);
    if runs.is_empty() {
        return None;
    }
    runs.sort_unstable();
    Some(runs[runs.len() / 2] as f32)
}

/// Typical glyph height in px of the text in a screenshot (any polarity).
pub fn text_height(img: &RgbaImage) -> Option<f32> {
    let mut gray = image::imageops::grayscale(img);
    if border_mean(&gray) < 128.0 {
        image::imageops::invert(&mut gray);
    }
    glyph_height(&gray)
}

/// Normalise a crop for OCR. Returns the image plus (scale, pad) to map boxes back.
pub fn preprocess(img: &RgbaImage, p: &Prep, max_dim: u32) -> (RgbaImage, f32, u32) {
    let (w, h) = img.dimensions();
    let mut gray = image::imageops::grayscale(img);
    let dark_bg = border_mean(&gray) < 128.0;
    let invert = p.invert_dark && dark_bg;
    if invert {
        image::imageops::invert(&mut gray);
    }
    let mut scale = if p.target_h <= 0.0 {
        if w.min(h) < 160 { 3.0 } else if w.min(h) < 400 { 2.0 } else { 1.0 }
    } else {
        glyph_height(&gray).map(|gh| (p.target_h / gh).clamp(1.0, 6.0)).unwrap_or(2.0)
    };
    let pad = p.pad;
    while (w as f32 * scale) as u32 + 2 * pad > max_dim || (h as f32 * scale) as u32 + 2 * pad > max_dim {
        scale *= 0.8;
    }
    let (nw, nh) = (((w as f32 * scale) as u32).max(1), ((h as f32 * scale) as u32).max(1));
    let body: RgbaImage = if p.gray {
        let g = if (scale - 1.0).abs() > 0.01 { image::imageops::resize(&gray, nw, nh, FilterType::CatmullRom) } else { gray };
        DynamicImage::ImageLuma8(g).to_rgba8()
    } else {
        let mut c = img.clone();
        if invert {
            image::imageops::invert(&mut c);
        }
        if (scale - 1.0).abs() > 0.01 { image::imageops::resize(&c, nw, nh, FilterType::CatmullRom) } else { c }
    };
    if pad == 0 {
        return (body, scale, 0);
    }
    // Pad with the (possibly inverted) background colour so the margin looks like page.
    let bg = {
        let g = image::imageops::grayscale(&body);
        let m = border_mean(&g) as u8;
        image::Rgba([m, m, m, 255])
    };
    let mut out = RgbaImage::from_pixel(nw + 2 * pad, nh + 2 * pad, bg);
    image::imageops::overlay(&mut out, &body, pad as i64, pad as i64);
    let _ = Luma([0u8]); // keep Luma import used across cfgs
    (out, scale, pad)
}

fn run(engine: &OcrEngine, img: &RgbaImage, scale: f32, pad: u32) -> windows::core::Result<Vec<Line>> {
    let (w, h) = img.dimensions();
    let mut bgra = img.as_raw().clone();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let buffer = writer.DetachBuffer()?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w as i32, h as i32)?;
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let pad = pad as f32;
    let mut lines = Vec::new();
    for line in result.Lines()? {
        let text = tidy_line(&line.Text()?.to_string());
        if text.is_empty() {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            x0 = x0.min(r.X);
            y0 = y0.min(r.Y);
            x1 = x1.max(r.X + r.Width);
            y1 = y1.max(r.Y + r.Height);
        }
        if x0 == f32::MAX {
            (x0, y0, x1, y1) = (pad, pad, pad, pad);
        }
        lines.push(Line { text, x: (x0 - pad) / scale, y: (y0 - pad) / scale, w: (x1 - x0) / scale, h: (y1 - y0) / scale });
    }
    lines.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));
    Ok(lines)
}

pub struct Recognized {
    pub lines: Vec<Line>,
    pub lang: String,
}

pub fn recognize(img: &RgbaImage) -> Result<Recognized, String> {
    recognize_with(img, &Prep::default())
}

/// Glyph heights for the multi-scale pass. Measured: no gain over the best single scale (the
/// remaining errors are systematic), so production uses one pass; kept for the experiment.
#[cfg(test)]
pub const ENSEMBLE_HEIGHTS: [f32; 3] = [24.0, 28.0, 32.0];

/// Edit distance over chars, ignoring whitespace.
#[cfg(test)]
pub(crate) fn text_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().filter(|c| !c.is_whitespace()).collect();
    let b: Vec<char> = b.chars().filter(|c| !c.is_whitespace()).collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + (ca != cb) as usize).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Read at several glyph heights and keep the reading that agrees most with the others.
#[cfg(test)]
pub fn recognize_ensemble(img: &RgbaImage, heights: &[f32]) -> Result<Recognized, String> {
    let mut runs: Vec<Recognized> = Vec::new();
    let mut last_err = None;
    for &h in heights {
        match recognize_with(img, &Prep { target_h: h, ..Prep::default() }) {
            Ok(r) => runs.push(r),
            Err(e) => last_err = Some(e),
        }
    }
    if runs.is_empty() {
        return Err(last_err.unwrap_or_else(|| "OCR 失败".into()));
    }
    let texts: Vec<String> = runs.iter().map(|r| r.lines.iter().map(|l| l.text.as_str()).collect()).collect();
    let best = (0..runs.len())
        .min_by_key(|&i| {
            // Prefer agreement; among equals, prefer the earlier (smaller, faster) scale.
            let d: usize = (0..runs.len()).filter(|&j| j != i).map(|j| text_distance(&texts[i], &texts[j])).sum();
            // An empty reading never wins over a non-empty one.
            (texts[i].trim().is_empty() as usize, d, i)
        })
        .unwrap();
    Ok(runs.swap_remove(best))
}

/// Recognise text in `img` after preprocessing. If nothing is found, the opposite polarity is
/// tried (the dark-background guess can be wrong for busy screenshots). When an English pack is
/// installed, Latin text read by a non-English recogniser is re-read in English.
pub fn recognize_with(img: &RgbaImage, prep: &Prep) -> Result<Recognized, String> {
    let primary = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| "系统没有可用的 OCR 语言包".to_string())?;
    let primary_tag = primary.RecognizerLanguage().and_then(|l| l.LanguageTag()).map(|t| t.to_string()).unwrap_or_default();
    let max = OcrEngine::MaxImageDimension().unwrap_or(10_000).max(1000);

    let (mut work, mut scale, mut pad) = preprocess(img, prep, max);
    let mut lines = run(&primary, &work, scale, pad).map_err(|e| format!("OCR 失败：{e}"))?;
    if lines.is_empty() {
        let alt = Prep { invert_dark: !prep.invert_dark, ..*prep };
        let (w2, s2, p2) = preprocess(img, &alt, max);
        let l2 = run(&primary, &w2, s2, p2).map_err(|e| format!("OCR 失败：{e}"))?;
        if !l2.is_empty() {
            (work, scale, pad, lines) = (w2, s2, p2, l2);
        }
    }
    let mut lang = primary_tag.clone();
    let joined: String = lines.iter().map(|l| l.text.as_str()).collect();
    if !joined.is_empty() && !primary_tag.starts_with("en") && lines.iter().any(|l| is_latin_line(&l.text)) {
        if let Some(en) = engine_for("en-US").or_else(|| engine_for("en")) {
            if let Ok(l2) = run(&en, &work, scale, pad) {
                if cjk_ratio(&joined) < 0.1 && !l2.is_empty() {
                    lines = l2;
                    lang = "en".into();
                } else if prefer_latin(&mut lines, &l2) > 0 {
                    lang = format!("{primary_tag}+en");
                }
            }
        }
    }
    Ok(Recognized { lines, lang })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lev(a: &[char], b: &[char]) -> usize {
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        for (i, ca) in a.iter().enumerate() {
            let mut cur = vec![i + 1; b.len() + 1];
            for (j, cb) in b.iter().enumerate() {
                cur[j + 1] = (prev[j] + (ca != cb) as usize).min(prev[j + 1] + 1).min(cur[j] + 1);
            }
            prev = cur;
        }
        prev[b.len()]
    }

    /// Character accuracy, ignoring whitespace (spacing differs between recognisers).
    fn accuracy(got: &str, truth: &str) -> f64 {
        let g: Vec<char> = got.chars().filter(|c| !c.is_whitespace()).collect();
        let t: Vec<char> = truth.chars().filter(|c| !c.is_whitespace()).collect();
        1.0 - lev(&g, &t) as f64 / t.len().max(1) as f64
    }

    #[test]
    fn otsu_and_glyph_height_on_synthetic_lines() {
        let mut g = GrayImage::from_pixel(200, 60, Luma([250]));
        for y in (10..24).chain(36..50) {
            for x in 20..180 {
                if x % 3 != 0 {
                    g.put_pixel(x, y, Luma([20]));
                }
            }
        }
        let t = otsu(&g);
        assert!(t >= 20 && t < 250, "{t}");
        assert_eq!(glyph_height(&g), Some(14.0));
    }

    #[test]
    fn preprocess_inverts_dark_and_scales_to_target() {
        let mut img = RgbaImage::from_pixel(300, 40, image::Rgba([25, 25, 30, 255]));
        for y in 13..27 {
            for x in 10..290 {
                if x % 4 != 0 {
                    img.put_pixel(x, y, image::Rgba([230, 230, 230, 255]));
                }
            }
        }
        let (out, scale, pad) = preprocess(&img, &Prep::default(), 10_000);
        assert!((scale - Prep::default().target_h / 14.0).abs() < 0.05, "{scale}");
        assert_eq!(pad, 24);
        assert!(out.get_pixel(0, 0)[0] > 200, "background should be light after inversion");
    }

    /// Compares preprocessing variants on tests/ocr-samples (real + synthetic screenshots).
    /// Run: cargo test --lib ocr_experiment -- --ignored --nocapture
    #[test]
    #[ignore]
    fn ocr_experiment() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ocr-samples");
        let mut samples: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "png")).collect();
        samples.sort();
        let variants: Vec<(&str, Prep)> = vec![
            ("legacy", LEGACY),
            ("invert", Prep { invert_dark: true, ..LEGACY }),
            ("inv+gray", Prep { invert_dark: true, gray: true, ..LEGACY }),
            ("h24", Prep { target_h: 24.0, ..Prep::default() }),
            ("h27", Prep { target_h: 27.0, ..Prep::default() }),
            ("h30", Prep { target_h: 30.0, ..Prep::default() }),
            ("h33", Prep { target_h: 33.0, ..Prep::default() }),
            ("h36", Prep { target_h: 36.0, ..Prep::default() }),
            ("ens 24/28/32", Prep::default()),
            ("ens 24..36", Prep::default()),
        ];
        print!("{:<26}", "sample");
        for (n, _) in &variants {
            print!("{n:>14}");
        }
        println!();
        let mut totals = vec![0f64; variants.len()];
        for s in &samples {
            let truth = std::fs::read_to_string(s.with_extension("txt")).unwrap();
            let img = image::open(s).unwrap().to_rgba8();
            print!("{:<26}", s.file_stem().unwrap().to_string_lossy());
            for (i, (name, p)) in variants.iter().enumerate() {
                let res = match *name {
                    "ens 24/28/32" => recognize_ensemble(&img, &ENSEMBLE_HEIGHTS),
                    "ens 24..36" => recognize_ensemble(&img, &[24.0, 27.0, 30.0, 33.0, 36.0]),
                    _ => recognize_with(&img, p),
                };
                let got = res.map(|r| r.lines.iter().map(|l| l.text.clone()).collect::<String>()).unwrap_or_default();
                let a = accuracy(&got, &truth);
                totals[i] += a;
                print!("{:>13.1}%", a * 100.0);
            }
            println!();
        }
        print!("{:<26}", "AVERAGE");
        for t in &totals {
            print!("{:>13.1}%", t / samples.len() as f64 * 100.0);
        }
        println!();
    }
}

#[cfg(test)]
mod show {
    /// Print what the default pipeline reads for one sample: OCR_SAMPLE=<stem> cargo test --lib ocr_show -- --ignored --nocapture
    #[test]
    #[ignore]
    fn ocr_show() {
        let stem = std::env::var("OCR_SAMPLE").unwrap_or_else(|_| "dark-zh-small".into());
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ocr-samples").join(format!("{stem}.png"));
        let img = image::open(&p).unwrap().to_rgba8();
        let r = super::recognize(&img).unwrap();
        let out: String = r.lines.iter().map(|l| format!("{}
", l.text)).collect();
        std::fs::write(p.with_extension("ocr.txt"), out).unwrap();
    }
}
