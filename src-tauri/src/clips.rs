//! Clipboard history storage. Platform-independent: the Windows listener in
//! `winclip.rs` hands captured content to `record()`.

use std::{
    collections::HashSet,
    fs,
    io::Cursor,
    path::Path,
};

use image::{DynamicImage, ImageFormat};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::{db::Db, settings::Settings};

/// Text larger than this is not recorded (it is almost always an accidental bulk copy).
const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;
/// Clipboard updates for identical content closer together than this count as one copy.
const DUPLICATE_WINDOW_MS: i64 = 1500;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: i64,
    /// "text" | "image" | "files"
    pub kind: String,
    /// Text content; for "files" one absolute path per line.
    pub text: Option<String>,
    pub hash: String,
    /// Absolute path of the full PNG (images only).
    pub image: Option<String>,
    pub thumb: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    /// Bytes for text/images, number of entries for files.
    pub size: i64,
    pub source: Option<String>,
    pub pinned: bool,
    pub copy_count: i64,
    /// Last time this content was copied (ms since epoch).
    pub created_at: i64,
}

pub enum Captured {
    Text(String),
    Files(Vec<String>),
    /// BMP file bytes as returned by the Windows clipboard.
    Image(Vec<u8>),
}

const COLS: &str = "id, kind, text, hash, image, thumb, width, height, size, source, pinned, copy_count, created_at";

fn from_row(r: &Row) -> rusqlite::Result<Clip> {
    Ok(Clip {
        id: r.get(0)?,
        kind: r.get(1)?,
        text: r.get(2)?,
        hash: r.get(3)?,
        image: r.get(4)?,
        thumb: r.get(5)?,
        width: r.get(6)?,
        height: r.get(7)?,
        size: r.get(8)?,
        source: r.get(9)?,
        pinned: r.get::<_, i64>(10)? != 0,
        copy_count: r.get(11)?,
        created_at: r.get(12)?,
    })
}

/// FNV-1a: stable across Rust versions, so hashes stored in the database stay valid.
pub fn fnv64(parts: &[&[u8]]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in *p {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h ^= 0xff; // separator so ("ab","c") != ("a","bc")
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Insert a new entry, or move an identical existing one to the top.
/// Returns the row id and whether it was newly inserted.
pub fn upsert(conn: &Connection, c: &Clip, now: i64) -> rusqlite::Result<(i64, bool)> {
    if let Some((id, last)) = conn
        .query_row("SELECT id, created_at FROM clips WHERE hash = ?1", [&c.hash], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
        .optional()?
    {
        // Apps often write the clipboard in several steps, each firing an update; those
        // repeats within a short window are one copy, not several.
        let bump = if now - last > DUPLICATE_WINDOW_MS { 1 } else { 0 };
        conn.execute("UPDATE clips SET created_at = ?1, copy_count = copy_count + ?2 WHERE id = ?3", params![now, bump, id])?;
        return Ok((id, false));
    }
    conn.execute(
        "INSERT INTO clips (kind, text, hash, image, thumb, width, height, size, source, pinned, copy_count, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, 1, ?10)",
        params![c.kind, c.text, c.hash, c.image, c.thumb, c.width, c.height, c.size, c.source, now],
    )?;
    Ok((conn.last_insert_rowid(), true))
}

/// Drop unpinned entries beyond the configured limits. Returns image files to delete.
pub fn prune(conn: &Connection, max_items: u32, max_days: u32, now: i64) -> rusqlite::Result<Vec<String>> {
    let cutoff = if max_days > 0 { now - max_days as i64 * 86_400_000 } else { i64::MIN };
    let doomed: Vec<(i64, Option<String>, Option<String>)> = conn
        .prepare(
            "SELECT id, image, thumb FROM clips WHERE pinned = 0 AND (created_at < ?1 OR id NOT IN
               (SELECT id FROM clips WHERE pinned = 0 ORDER BY created_at DESC LIMIT ?2))",
        )?
        .query_map(params![cutoff, max_items], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut files = Vec::new();
    for (id, img, thumb) in doomed {
        conn.execute("DELETE FROM clips WHERE id = ?1", [id])?;
        files.extend(img);
        files.extend(thumb);
    }
    Ok(files)
}

fn escape_like(q: &str) -> String {
    q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

pub fn list(conn: &Connection, query: &str, filter: &str, limit: u32, offset: u32) -> rusqlite::Result<Vec<Clip>> {
    let like = format!("%{}%", escape_like(query.trim()));
    let sql = format!(
        "SELECT {COLS} FROM clips
         WHERE (?1 = '' OR text LIKE ?2 ESCAPE '\\' OR source LIKE ?2 ESCAPE '\\')
           AND CASE ?3 WHEN 'text' THEN kind = 'text' WHEN 'image' THEN kind = 'image'
                       WHEN 'files' THEN kind = 'files' WHEN 'pinned' THEN pinned = 1 ELSE 1 END
         ORDER BY created_at DESC, id DESC LIMIT ?4 OFFSET ?5"
    );
    let rows = conn
        .prepare(&sql)?
        .query_map(params![query.trim(), like, filter, limit, offset], from_row)?
        .collect();
    rows
}

pub fn get(conn: &Connection, id: i64) -> rusqlite::Result<Option<Clip>> {
    conn.query_row(&format!("SELECT {COLS} FROM clips WHERE id = ?1"), [id], from_row).optional()
}

pub fn count(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("SELECT COUNT(*) FROM clips", [], |r| r.get(0))
}

pub fn set_pinned(conn: &Connection, id: i64, pinned: bool) -> rusqlite::Result<()> {
    conn.execute("UPDATE clips SET pinned = ?1 WHERE id = ?2", params![pinned as i64, id]).map(|_| ())
}

/// Removes the row but keeps image files so the deletion can be undone;
/// unreferenced files are swept on the next start.
pub fn delete(conn: &Connection, id: i64) -> rusqlite::Result<Option<Clip>> {
    let clip = get(conn, id)?;
    conn.execute("DELETE FROM clips WHERE id = ?1", [id])?;
    Ok(clip)
}

pub fn restore(conn: &Connection, c: &Clip) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO clips (id, kind, text, hash, image, thumb, width, height, size, source, pinned, copy_count, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![c.id, c.kind, c.text, c.hash, c.image, c.thumb, c.width, c.height, c.size, c.source, c.pinned as i64, c.copy_count, c.created_at],
    )
    .map(|_| ())
}

/// Delete everything (optionally keeping pinned). Returns (rows removed, files to delete).
pub fn clear(conn: &Connection, keep_pinned: bool) -> rusqlite::Result<(usize, Vec<String>)> {
    let cond = if keep_pinned { "WHERE pinned = 0" } else { "" };
    let files: Vec<String> = conn
        .prepare(&format!("SELECT image, thumb FROM clips {cond}"))?
        .query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)))?
        .filter_map(Result::ok)
        .flat_map(|(a, b)| a.into_iter().chain(b))
        .collect();
    let n = conn.execute(&format!("DELETE FROM clips {cond}"), [])?;
    Ok((n, files))
}

pub fn referenced_files(conn: &Connection) -> rusqlite::Result<HashSet<String>> {
    conn.prepare("SELECT image, thumb FROM clips WHERE kind = 'image'")?
        .query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)))?
        .map(|r| r.map(|(a, b)| a.into_iter().chain(b).collect::<Vec<_>>()))
        .collect::<rusqlite::Result<Vec<_>>>()
        .map(|v| v.into_iter().flatten().collect())
}

pub fn remove_files(files: &[String]) {
    for f in files {
        let _ = fs::remove_file(f);
    }
}

/// Delete image files in `dir` that no row references (left over from undo-able deletes).
pub fn sweep_orphans(db: &Db, dir: &Path) {
    let Ok(keep) = db.with(referenced_files) else { return };
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path().to_string_lossy().into_owned();
        if !keep.contains(&p) {
            let _ = fs::remove_file(&p);
        }
    }
}

struct SavedImage { image: String, thumb: String, width: i64, height: i64, size: i64 }

fn save_image(dir: &Path, hash: &str, bmp: &[u8]) -> Result<SavedImage, String> {
    let img = image::load_from_memory_with_format(bmp, ImageFormat::Bmp).map_err(|e| format!("无法读取剪贴板图片：{e}"))?;
    let mut rgba = img.to_rgba8();
    // 32-bit clipboard bitmaps often carry an all-zero alpha channel; treat those as opaque.
    if rgba.pixels().all(|p| p[3] == 0) {
        rgba.pixels_mut().for_each(|p| p[3] = 255);
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let full = dir.join(format!("{hash}.png"));
    let thumb = dir.join(format!("{hash}_t.png"));
    let (w, h) = rgba.dimensions();
    let dynimg = DynamicImage::ImageRgba8(rgba);
    dynimg.save(&full).map_err(|e| e.to_string())?;
    dynimg.thumbnail(360, 240).save(&thumb).map_err(|e| e.to_string())?;
    let size = fs::metadata(&full).map(|m| m.len() as i64).unwrap_or(0);
    Ok(SavedImage {
        image: full.to_string_lossy().into_owned(),
        thumb: thumb.to_string_lossy().into_owned(),
        width: w as i64,
        height: h as i64,
        size,
    })
}

/// Encode a stored image as BMP for writing back to the clipboard.
pub fn image_as_bmp(path: &str) -> Result<Vec<u8>, String> {
    let img = image::open(path).map_err(|e| format!("图片已丢失：{e}"))?;
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(img.to_rgb8()).write_to(&mut out, ImageFormat::Bmp).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

fn blank(kind: &str, hash: String, source: Option<String>) -> Clip {
    Clip {
        id: 0, kind: kind.into(), text: None, hash, image: None, thumb: None, width: None, height: None,
        size: 0, source, pinned: false, copy_count: 1, created_at: 0,
    }
}

/// Turn captured clipboard content into a stored entry. Returns `None` when the content is
/// skipped (empty / too big). Applies retention limits afterwards.
pub fn record(db: &Db, dir: &Path, cap: Captured, source: Option<String>, s: &Settings, now: i64) -> Result<Option<i64>, String> {
    let clip = match cap {
        Captured::Text(t) => {
            if t.trim().is_empty() || t.len() > MAX_TEXT_BYTES {
                return Ok(None);
            }
            let mut c = blank("text", fnv64(&[b"text", t.as_bytes()]), source);
            c.size = t.len() as i64;
            c.text = Some(t);
            c
        }
        Captured::Files(files) => {
            if files.is_empty() {
                return Ok(None);
            }
            let joined = files.join("\n");
            let mut c = blank("files", fnv64(&[b"files", joined.as_bytes()]), source);
            c.size = files.len() as i64;
            c.text = Some(joined);
            c
        }
        Captured::Image(bmp) => {
            let hash = fnv64(&[b"image", &bmp]);
            // Already stored: just bump it, no need to re-encode.
            if db.with(|c| c.query_row("SELECT 1 FROM clips WHERE hash = ?1", [&hash], |_| Ok(())).optional())?.is_some() {
                blank("image", hash, source)
            } else {
                let saved = save_image(dir, &hash, &bmp)?;
                let mut c = blank("image", hash, source);
                c.image = Some(saved.image);
                c.thumb = Some(saved.thumb);
                c.width = Some(saved.width);
                c.height = Some(saved.height);
                c.size = saved.size;
                c
            }
        }
    };
    let (id, _) = db.with(|c| upsert(c, &clip, now))?;
    let files = db.with(|c| prune(c, s.clipboard_max_items, s.clipboard_max_days, now))?;
    remove_files(&files);
    Ok(Some(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(db: &Db, t: &str, now: i64) -> i64 {
        record(db, Path::new("."), Captured::Text(t.into()), Some("Code".into()), &Settings::default(), now).unwrap().unwrap()
    }

    #[test]
    fn duplicate_copy_moves_to_top_and_counts() {
        let db = Db::open_in_memory();
        let a = text(&db, "alpha", 1);
        text(&db, "beta", 2);
        assert_eq!(text(&db, "alpha", 5_000), a);
        let rows = db.with(|c| list(c, "", "all", 10, 0)).unwrap();
        assert_eq!(rows.iter().map(|r| r.text.clone().unwrap()).collect::<Vec<_>>(), ["alpha", "beta"]);
        assert_eq!(rows[0].copy_count, 2);
        // a burst of update notifications for one copy is counted once
        text(&db, "alpha", 5_200);
        text(&db, "alpha", 5_400);
        assert_eq!(db.with(|c| get(c, a)).unwrap().unwrap().copy_count, 2);
    }

    #[test]
    fn blank_text_is_ignored() {
        let db = Db::open_in_memory();
        let r = record(&db, Path::new("."), Captured::Text("  \n".into()), None, &Settings::default(), 1).unwrap();
        assert_eq!(r, None);
    }

    #[test]
    fn search_filter_and_like_escaping() {
        let db = Db::open_in_memory();
        text(&db, "100% done", 1);
        text(&db, "1000 items", 2);
        record(&db, Path::new("."), Captured::Files(vec!["C:\\a.png".into()]), None, &Settings::default(), 3).unwrap();
        let q = |q: &str, f: &str| db.with(|c| list(c, q, f, 10, 0)).unwrap().len();
        assert_eq!(q("100%", "all"), 1);
        assert_eq!(q("100", "all"), 2);
        assert_eq!(q("", "files"), 1);
        assert_eq!(q("", "text"), 2);
        assert_eq!(q("code", "all"), 2); // matches source
    }

    #[test]
    fn prune_keeps_pinned_and_newest() {
        let db = Db::open_in_memory();
        let old = text(&db, "old pinned", 1);
        db.with(|c| set_pinned(c, old, true)).unwrap();
        for i in 0..60 {
            text(&db, &format!("item {i}"), 10 + i);
        }
        db.with(|c| prune(c, 50, 0, 100)).unwrap();
        let rows = db.with(|c| list(c, "", "all", 100, 0)).unwrap();
        assert_eq!(rows.len(), 51);
        assert!(rows.iter().any(|r| r.id == old));
        assert!(!rows.iter().any(|r| r.text.as_deref() == Some("item 0")));
        // age limit: everything unpinned older than one day goes
        db.with(|c| prune(c, 1000, 1, 86_400_000 + 200)).unwrap();
        assert_eq!(db.with(|c| list(c, "", "all", 100, 0)).unwrap().len(), 1);
    }

    #[test]
    fn delete_then_restore_roundtrip() {
        let db = Db::open_in_memory();
        let id = text(&db, "keep me", 1);
        let gone = db.with(|c| delete(c, id)).unwrap().unwrap();
        assert_eq!(db.with(count).unwrap(), 0);
        db.with(|c| restore(c, &gone)).unwrap();
        assert_eq!(db.with(|c| get(c, id)).unwrap(), Some(gone));
    }

    #[test]
    fn image_is_stored_as_png_with_thumbnail() {
        let dir = std::env::temp_dir().join(format!("pocket-test-{}", std::process::id()));
        let mut bmp = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(800, 400).write_to(&mut bmp, ImageFormat::Bmp).unwrap();
        let db = Db::open_in_memory();
        record(&db, &dir, Captured::Image(bmp.into_inner()), None, &Settings::default(), 1).unwrap();
        let c = &db.with(|c| list(c, "", "image", 1, 0)).unwrap()[0];
        assert_eq!((c.width, c.height), (Some(800), Some(400)));
        let t = image::open(c.thumb.as_ref().unwrap()).unwrap();
        assert!(t.width() <= 360 && t.height() <= 240);
        assert!(image_as_bmp(c.image.as_ref().unwrap()).unwrap().starts_with(b"BM"));
        let _ = fs::remove_dir_all(dir);
    }
}
