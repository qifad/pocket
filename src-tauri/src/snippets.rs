use chrono::{DateTime, Local};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    #[serde(default)]
    pub id: Option<i64>,
    /// Typed after ";" in the launcher, e.g. "date" for ";date".
    pub keyword: String,
    pub name: String,
    pub body: String,
    #[serde(default)]
    pub use_count: i64,
    #[serde(default)]
    pub updated_at: i64,
}

const COLS: &str = "id, keyword, name, body, use_count, updated_at";

fn from_row(r: &Row) -> rusqlite::Result<Snippet> {
    Ok(Snippet { id: r.get(0)?, keyword: r.get(1)?, name: r.get(2)?, body: r.get(3)?, use_count: r.get(4)?, updated_at: r.get(5)? })
}

pub fn list(conn: &Connection, query: &str) -> rusqlite::Result<Vec<Snippet>> {
    let like = format!("%{}%", query.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
    let rows = conn
        .prepare(&format!(
            "SELECT {COLS} FROM snippets
             WHERE ?1 = '' OR keyword LIKE ?2 ESCAPE '\\' OR name LIKE ?2 ESCAPE '\\' OR body LIKE ?2 ESCAPE '\\'
             ORDER BY (keyword LIKE ?3 ESCAPE '\\') DESC, use_count DESC, keyword"
        ))?
        .query_map(params![query.trim(), like, format!("{}%", query.trim())], from_row)?
        .collect();
    rows
}

pub fn get(conn: &Connection, id: i64) -> rusqlite::Result<Option<Snippet>> {
    conn.query_row(&format!("SELECT {COLS} FROM snippets WHERE id = ?1"), [id], from_row).optional()
}

/// Insert (id = None) or update. Validates and normalises the keyword.
pub fn save(conn: &Connection, s: &Snippet, now: i64) -> Result<Snippet, String> {
    let keyword = s.keyword.trim().trim_start_matches(';').to_string();
    if keyword.is_empty() || keyword.chars().any(char::is_whitespace) {
        return Err("关键词不能为空，也不能包含空格".into());
    }
    let name = if s.name.trim().is_empty() { keyword.clone() } else { s.name.trim().to_string() };
    if s.body.is_empty() {
        return Err("片段内容不能为空".into());
    }
    let res = match s.id {
        Some(id) => conn
            .execute("UPDATE snippets SET keyword = ?1, name = ?2, body = ?3, updated_at = ?4 WHERE id = ?5", params![keyword, name, s.body, now, id])
            .map(|_| id),
        None => conn
            .execute("INSERT INTO snippets (keyword, name, body, updated_at) VALUES (?1, ?2, ?3, ?4)", params![keyword, name, s.body, now])
            .map(|_| conn.last_insert_rowid()),
    };
    let id = res.map_err(|e| match e {
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => format!("关键词 ;{keyword} 已被其他片段使用"),
        e => format!("保存失败：{e}"),
    })?;
    get(conn, id).map_err(|e| e.to_string())?.ok_or_else(|| "片段不存在".into())
}

pub fn delete(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM snippets WHERE id = ?1", [id]).map(|_| ())
}

pub fn bump(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute("UPDATE snippets SET use_count = use_count + 1 WHERE id = ?1", [id]).map(|_| ())
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Expanded {
    pub text: String,
    /// How many characters the caret must move left after pasting to land on `{cursor}`.
    pub cursor_back: usize,
}

/// Replace {date} {time} {datetime} {clipboard} and place {cursor}.
pub fn expand(body: &str, now: DateTime<Local>, clipboard: impl FnOnce() -> Option<String>) -> Expanded {
    let mut text = body
        .replace("{datetime}", &now.format("%Y-%m-%d %H:%M").to_string())
        .replace("{date}", &now.format("%Y-%m-%d").to_string())
        .replace("{time}", &now.format("%H:%M").to_string());
    if text.contains("{clipboard}") {
        text = text.replace("{clipboard}", &clipboard().unwrap_or_default());
    }
    let cursor_back = match text.find("{cursor}") {
        Some(i) => {
            // Count UTF-16 units: that is what one Left-arrow press moves over in Windows edit controls.
            let after = text[i + "{cursor}".len()..].replace("{cursor}", "");
            after.replace("\r\n", "\n").encode_utf16().count()
        }
        None => 0,
    };
    Expanded { text: text.replace("{cursor}", ""), cursor_back }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use chrono::TimeZone;

    fn at() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 11, 28, 21, 4, 0).unwrap()
    }

    #[test]
    fn expands_variables_and_cursor() {
        let e = expand("[{date} {time}] {clipboard}: {cursor}!!", at(), || Some("hi".into()));
        assert_eq!(e.text, "[2026-11-28 21:04] hi: !!");
        assert_eq!(e.cursor_back, 2);
        assert_eq!(expand("{datetime}", at(), || None).text, "2026-11-28 21:04");
        assert_eq!(expand("no vars", at(), || panic!("clipboard read when not needed")).cursor_back, 0);
    }

    #[test]
    fn save_validates_and_detects_duplicates() {
        let db = Db::open_in_memory();
        let new = |k: &str| Snippet { id: None, keyword: k.into(), name: "".into(), body: "x".into(), use_count: 0, updated_at: 0 };
        let s = db.with(|c| Ok(save(c, &new(";sig"), 5))).unwrap().unwrap();
        assert_eq!((s.keyword.as_str(), s.name.as_str()), ("sig", "sig"));
        assert!(db.with(|c| Ok(save(c, &new("sig"), 6))).unwrap().unwrap_err().contains("已被"));
        assert!(db.with(|c| Ok(save(c, &new("has space"), 6))).unwrap().is_err());
        // seeded snippets from the migration are present and searchable
        assert!(db.with(|c| list(c, "dat")).unwrap().iter().any(|s| s.keyword == "date"));
    }
}
