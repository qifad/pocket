//! Notes and todos (M5). Plain SQL over the `notes` and `todos` tables; commands live in
//! `desk_commands.rs`, the focus timer in `focus.rs`.

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

pub const NOTE_COLORS: &[&str] = &["plain", "yellow", "green", "blue", "pink", "violet"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub color: String,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Todo {
    pub id: i64,
    pub text: String,
    pub done: bool,
    pub sort: f64,
    pub due_at: Option<i64>,
    pub remind: bool,
    pub created_at: i64,
    pub done_at: Option<i64>,
}

fn note_row(r: &Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: r.get(0)?,
        title: r.get(1)?,
        body: r.get(2)?,
        color: r.get(3)?,
        pinned: r.get(4)?,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

const NOTE_COLS: &str = "id, title, body, color, pinned, created_at, updated_at";

/// Pinned first, then most recently edited.
pub fn notes_list(c: &Connection) -> rusqlite::Result<Vec<Note>> {
    let mut st = c.prepare(&format!("SELECT {NOTE_COLS} FROM notes ORDER BY pinned DESC, updated_at DESC, id DESC"))?;
    let rows = st.query_map([], note_row)?;
    rows.collect()
}

pub fn note_get(c: &Connection, id: i64) -> rusqlite::Result<Option<Note>> {
    c.query_row(&format!("SELECT {NOTE_COLS} FROM notes WHERE id = ?1"), [id], note_row).optional()
}

pub fn note_create(c: &Connection, now: i64) -> rusqlite::Result<Note> {
    c.execute("INSERT INTO notes (created_at, updated_at) VALUES (?1, ?1)", [now])?;
    Ok(note_get(c, c.last_insert_rowid())?.expect("just inserted"))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NotePatch {
    pub title: Option<String>,
    pub body: Option<String>,
    pub color: Option<String>,
    pub pinned: Option<bool>,
}

/// Only text edits move a note up the list; recolouring or pinning keeps its place.
pub fn note_update(c: &Connection, id: i64, p: &NotePatch, now: i64) -> rusqlite::Result<Option<Note>> {
    let Some(mut n) = note_get(c, id)? else { return Ok(None) };
    let edited = p.title.as_ref().is_some_and(|t| *t != n.title) || p.body.as_ref().is_some_and(|b| *b != n.body);
    if let Some(t) = &p.title {
        n.title = t.clone();
    }
    if let Some(b) = &p.body {
        n.body = b.clone();
    }
    if let Some(col) = p.color.as_deref().filter(|c| NOTE_COLORS.contains(c)) {
        n.color = col.to_string();
    }
    if let Some(pin) = p.pinned {
        n.pinned = pin;
    }
    if edited {
        n.updated_at = now;
    }
    c.execute(
        "UPDATE notes SET title = ?2, body = ?3, color = ?4, pinned = ?5, updated_at = ?6 WHERE id = ?1",
        params![id, n.title, n.body, n.color, n.pinned, n.updated_at],
    )?;
    Ok(Some(n))
}

pub fn note_delete(c: &Connection, id: i64) -> rusqlite::Result<Option<Note>> {
    let n = note_get(c, id)?;
    c.execute("DELETE FROM notes WHERE id = ?1", [id])?;
    Ok(n)
}

/// Undo of a delete: put the note back with its original id and times.
pub fn note_restore(c: &Connection, n: &Note) -> rusqlite::Result<()> {
    c.execute(
        &format!("INSERT OR REPLACE INTO notes ({NOTE_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"),
        params![n.id, n.title, n.body, n.color, n.pinned, n.created_at, n.updated_at],
    )?;
    Ok(())
}

fn todo_row(r: &Row) -> rusqlite::Result<Todo> {
    Ok(Todo {
        id: r.get(0)?,
        text: r.get(1)?,
        done: r.get(2)?,
        sort: r.get(3)?,
        due_at: r.get(4)?,
        remind: r.get(5)?,
        created_at: r.get(6)?,
        done_at: r.get(7)?,
    })
}

const TODO_COLS: &str = "id, text, done, sort, due_at, remind, created_at, done_at";

/// Open items in their manual order, then finished ones (most recent first).
/// Finished items older than `keep_done_since` are left out (they stay in the table).
pub fn todos_list(c: &Connection, keep_done_since: i64) -> rusqlite::Result<Vec<Todo>> {
    let mut st = c.prepare(&format!(
        "SELECT {TODO_COLS} FROM todos WHERE done = 0 OR done_at >= ?1
         ORDER BY done, CASE WHEN done = 0 THEN sort END, done_at DESC, id"
    ))?;
    let rows = st.query_map([keep_done_since], todo_row)?;
    rows.collect()
}

pub fn todo_get(c: &Connection, id: i64) -> rusqlite::Result<Option<Todo>> {
    c.query_row(&format!("SELECT {TODO_COLS} FROM todos WHERE id = ?1"), [id], todo_row).optional()
}

/// New items go to the top of the open list.
pub fn todo_add(c: &Connection, text: &str, due_at: Option<i64>, remind: bool, now: i64) -> rusqlite::Result<Todo> {
    let top: f64 = c.query_row("SELECT COALESCE(MIN(sort), 1.0) FROM todos WHERE done = 0", [], |r| r.get(0))?;
    c.execute(
        "INSERT INTO todos (text, sort, due_at, remind, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![text, top - 1.0, due_at, remind && due_at.is_some(), now],
    )?;
    Ok(todo_get(c, c.last_insert_rowid())?.expect("just inserted"))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TodoPatch {
    pub text: Option<String>,
    pub done: Option<bool>,
    /// `Some(None)` clears the due date.
    #[serde(default, deserialize_with = "double_option")]
    pub due_at: Option<Option<i64>>,
    pub remind: Option<bool>,
}

/// `{"dueAt": null}` (clear) must differ from a missing key (keep): a present key, even null,
/// becomes `Some(..)`; `#[serde(default)]` turns a missing one into `None`.
fn double_option<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<i64>>, D::Error> {
    Option::<i64>::deserialize(d).map(Some)
}

pub fn todo_update(c: &Connection, id: i64, p: &TodoPatch, now: i64) -> rusqlite::Result<Option<Todo>> {
    let Some(mut t) = todo_get(c, id)? else { return Ok(None) };
    if let Some(x) = &p.text {
        t.text = x.clone();
    }
    if let Some(d) = p.done {
        if d != t.done {
            t.done = d;
            t.done_at = d.then_some(now);
            if !d {
                // Reopened items come back at the top.
                t.sort = c.query_row("SELECT COALESCE(MIN(sort), 1.0) FROM todos WHERE done = 0", [], |r| r.get::<_, f64>(0))? - 1.0;
            }
        }
    }
    let mut reset_reminder = false;
    if let Some(d) = p.due_at {
        reset_reminder = d != t.due_at;
        t.due_at = d;
    }
    if let Some(r) = p.remind {
        reset_reminder |= r != t.remind;
        t.remind = r;
    }
    t.remind &= t.due_at.is_some();
    c.execute(
        "UPDATE todos SET text = ?2, done = ?3, sort = ?4, due_at = ?5, remind = ?6, done_at = ?7,
         reminded = CASE WHEN ?8 THEN 0 ELSE reminded END WHERE id = ?1",
        params![id, t.text, t.done, t.sort, t.due_at, t.remind, t.done_at, reset_reminder],
    )?;
    Ok(Some(t))
}

/// Manual order of the open items: `ids` from top to bottom.
pub fn todos_reorder(c: &Connection, ids: &[i64]) -> rusqlite::Result<()> {
    let tx = c.unchecked_transaction()?;
    for (i, id) in ids.iter().enumerate() {
        tx.execute("UPDATE todos SET sort = ?2 WHERE id = ?1", params![id, i as f64])?;
    }
    tx.commit()
}

pub fn todo_delete(c: &Connection, id: i64) -> rusqlite::Result<Option<Todo>> {
    let t = todo_get(c, id)?;
    c.execute("DELETE FROM todos WHERE id = ?1", [id])?;
    Ok(t)
}

pub fn todo_restore(c: &Connection, t: &Todo) -> rusqlite::Result<()> {
    c.execute(
        &format!("INSERT OR REPLACE INTO todos ({TODO_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
        params![t.id, t.text, t.done, t.sort, t.due_at, t.remind, t.created_at, t.done_at],
    )?;
    Ok(())
}

pub fn todos_clear_done(c: &Connection) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM todos WHERE done = 1", [])
}

/// Open items whose reminder time has come; they are marked so each fires once.
pub fn take_due_reminders(c: &Connection, now: i64) -> rusqlite::Result<Vec<Todo>> {
    let mut st = c.prepare(&format!("SELECT {TODO_COLS} FROM todos WHERE done = 0 AND remind = 1 AND reminded = 0 AND due_at <= ?1"))?;
    let due: Vec<Todo> = st.query_map([now], todo_row)?.collect::<Result<_, _>>()?;
    for t in &due {
        c.execute("UPDATE todos SET reminded = 1 WHERE id = ?1", [t.id])?;
    }
    Ok(due)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn db() -> Db {
        let d = Db::open_in_memory();
        d.with(|c| c.execute("DELETE FROM notes", []).map(|_| ())).unwrap();
        d
    }

    #[test]
    fn notes_order_and_edit_time() {
        let d = db();
        d.with(|c| {
            let a = note_create(c, 10)?;
            let b = note_create(c, 20)?;
            assert_eq!(notes_list(c)?.iter().map(|n| n.id).collect::<Vec<_>>(), [b.id, a.id]);
            // Editing text moves a note up; pinning keeps its time but sorts first.
            note_update(c, a.id, &NotePatch { body: Some("x".into()), ..Default::default() }, 30)?;
            assert_eq!(notes_list(c)?[0].id, a.id);
            note_update(c, b.id, &NotePatch { pinned: Some(true), color: Some("bogus".into()), ..Default::default() }, 40)?;
            let l = notes_list(c)?;
            assert_eq!(l[0].id, b.id);
            assert_eq!(l[0].updated_at, 20);
            assert_eq!(l[0].color, "plain");
            let gone = note_delete(c, a.id)?.unwrap();
            assert_eq!(notes_list(c)?.len(), 1);
            note_restore(c, &gone)?;
            assert_eq!(note_get(c, a.id)?.unwrap().body, "x");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn todos_order_done_and_reorder() {
        let d = db();
        d.with(|c| {
            let a = todo_add(c, "a", None, false, 1)?;
            let b = todo_add(c, "b", None, false, 2)?;
            let ids = |c: &Connection| todos_list(c, 0).map(|l| l.iter().map(|t| t.id).collect::<Vec<_>>());
            assert_eq!(ids(c)?, [b.id, a.id]);
            todo_update(c, b.id, &TodoPatch { done: Some(true), ..Default::default() }, 5)?;
            assert_eq!(ids(c)?, [a.id, b.id]);
            // Finished long ago: hidden from the list.
            assert_eq!(todos_list(c, 6)?.len(), 1);
            todo_update(c, b.id, &TodoPatch { done: Some(false), ..Default::default() }, 7)?;
            assert_eq!(ids(c)?, [b.id, a.id]);
            todos_reorder(c, &[a.id, b.id])?;
            assert_eq!(ids(c)?, [a.id, b.id]);
            assert_eq!(todos_clear_done(c)?, 0);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn reminders_fire_once_and_rearm_on_change() {
        let d = db();
        d.with(|c| {
            let t = todo_add(c, "call", Some(100), true, 1)?;
            assert!(todo_add(c, "no time", None, true, 1)?.remind == false);
            assert!(take_due_reminders(c, 99)?.is_empty());
            assert_eq!(take_due_reminders(c, 100)?.len(), 1);
            assert!(take_due_reminders(c, 200)?.is_empty());
            todo_update(c, t.id, &TodoPatch { due_at: Some(Some(300)), ..Default::default() }, 2)?;
            assert_eq!(take_due_reminders(c, 300)?.len(), 1);
            // Clearing the date turns the reminder off.
            let t = todo_update(c, t.id, &TodoPatch { due_at: Some(None), ..Default::default() }, 3)?.unwrap();
            assert!(!t.remind && t.due_at.is_none());
            Ok(())
        })
        .unwrap();
    }
}
