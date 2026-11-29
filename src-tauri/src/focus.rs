//! Focus timer (pomodoro) and todo reminders.
//!
//! The timer lives here rather than in a webview so it keeps running with every window
//! closed, and so the tray tooltip can show the countdown. Webviews get a `focus-state`
//! event on every change and count down locally from `endsAt`.

use std::{sync::Mutex, time::Duration};

use chrono::{Local, TimeZone};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::{
    desk,
    state::{now_ms, AppState},
};

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct FocusState {
    /// "idle" | "focus" | "break" | "long"
    pub phase: String,
    pub running: bool,
    /// Wall-clock end while running (ms since epoch).
    pub ends_at: u64,
    /// Time left while paused; equal to `total_ms` before starting.
    pub remaining_ms: u64,
    pub total_ms: u64,
    /// When the current focus session began (for the record).
    pub started_at: u64,
    /// Focus sessions finished today.
    pub today: u32,
    /// Focus sessions since the last long break.
    pub cycle: u32,
}

#[derive(Default)]
pub struct Focus(Mutex<FocusState>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayStat {
    pub day: String,
    pub count: u32,
    pub minutes: u32,
}

fn start_of_today() -> i64 {
    let d = Local::now().date_naive();
    Local.from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).earliest().map(|t| t.timestamp_millis()).unwrap_or(0)
}

fn count_today(app: &AppHandle) -> u32 {
    app.state::<AppState>()
        .db
        .with(|c| c.query_row("SELECT COUNT(*) FROM focus_sessions WHERE ended_at >= ?1", [start_of_today()], |r| r.get(0)))
        .unwrap_or(0)
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        eprintln!("[pocket] notification failed: {e}");
    }
}

fn fmt_left(ms: u64) -> String {
    let s = ms.div_ceil(1000);
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn phase_name(p: &str) -> &'static str {
    match p {
        "focus" => "专注",
        "break" => "休息",
        "long" => "长休息",
        _ => "",
    }
}

fn update_tray(app: &AppHandle, s: &FocusState) {
    let Some(tray) = app.tray_by_id("pocket") else { return };
    let tip = if s.phase == "idle" {
        "Pocket".to_string()
    } else {
        let left = if s.running { s.ends_at.saturating_sub(now_ms()) } else { s.remaining_ms };
        format!("Pocket · {} {}{}", phase_name(&s.phase), fmt_left(left), if s.running { "" } else { "（已暂停）" })
    };
    let _ = tray.set_tooltip(Some(tip));
}

fn publish(app: &AppHandle, s: &FocusState) {
    update_tray(app, s);
    let _ = app.emit("focus-state", s.clone());
}

fn minutes(app: &AppHandle, phase: &str) -> u64 {
    let st = app.state::<AppState>();
    let s = st.settings();
    (match phase {
        "focus" => s.focus_minutes,
        "long" => s.long_break_minutes,
        _ => s.break_minutes,
    }) as u64
}

fn begin(app: &AppHandle, s: &mut FocusState, phase: &str) {
    let total = minutes(app, phase) * 60_000;
    let now = now_ms();
    s.phase = phase.into();
    s.running = true;
    s.total_ms = total;
    s.remaining_ms = total;
    s.ends_at = now + total;
    if phase == "focus" {
        s.started_at = now;
    }
}

fn idle(s: &mut FocusState) {
    s.phase = "idle".into();
    s.running = false;
    s.ends_at = 0;
    s.remaining_ms = 0;
    s.total_ms = 0;
}

/// The running phase reached its end.
fn finish(app: &AppHandle, s: &mut FocusState) {
    let now = now_ms();
    if s.phase == "focus" {
        let mins = (s.total_ms / 60_000) as i64;
        let started = s.started_at as i64;
        let _ = app.state::<AppState>().db.with(|c| {
            c.execute("INSERT INTO focus_sessions (started_at, ended_at, minutes) VALUES (?1, ?2, ?3)", rusqlite::params![started, now as i64, mins])
        });
        s.today = count_today(app);
        s.cycle += 1;
        let (every, auto) = {
            let st = app.state::<AppState>();
            let set = st.settings();
            (set.long_break_every.max(1), set.focus_auto_break)
        };
        let long = s.cycle % every == 0;
        let next = if long { "long" } else { "break" };
        let rest = minutes(app, next);
        if auto {
            begin(app, s, next);
        } else {
            idle(s);
        }
        notify(
            app,
            &format!("专注完成 · 今天第 {} 个", s.today),
            &if auto { format!("休息 {rest} 分钟，站起来走走。") } else { "准备好了就开始休息或下一个专注。".into() },
        );
    } else {
        if s.phase == "long" {
            s.cycle = 0;
        }
        idle(s);
        notify(app, "休息结束", "准备好了就开始下一个专注。");
    }
}

pub fn init(app: &AppHandle) {
    let mut s = FocusState::default();
    idle(&mut s);
    s.today = count_today(app);
    app.manage(Focus(Mutex::new(s)));

    let app = app.clone();
    std::thread::spawn(move || {
        let mut tick = 0u64;
        let mut day = Local::now().date_naive();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            tick += 1;
            {
                let f = app.state::<Focus>();
                let mut s = f.0.lock().unwrap_or_else(|e| e.into_inner());
                let mut changed = false;
                let today = Local::now().date_naive();
                if today != day {
                    day = today;
                    s.today = count_today(&app);
                    changed = true;
                }
                if s.running && now_ms() >= s.ends_at {
                    finish(&app, &mut s);
                    changed = true;
                }
                if changed {
                    publish(&app, &s);
                } else if s.running {
                    update_tray(&app, &s);
                }
            }
            if tick % 5 == 0 {
                check_reminders(&app);
            }
        }
    });
}

fn check_reminders(app: &AppHandle) {
    let due = app.state::<AppState>().db.with(|c| desk::take_due_reminders(c, now_ms() as i64)).unwrap_or_default();
    for t in &due {
        notify(app, "待办提醒", &t.text);
    }
    if !due.is_empty() {
        let _ = app.emit("todos-changed", ());
    }
}

/// `action`: "start" (focus from idle), "break" (start a break now), "toggle" (pause/resume),
/// "stop" (back to idle, an unfinished focus is not recorded), "skip" (end the phase now).
pub fn control(app: &AppHandle, action: &str) -> Result<FocusState, String> {
    let f = app.state::<Focus>();
    let mut s = f.0.lock().unwrap_or_else(|e| e.into_inner());
    let now = now_ms();
    match action {
        "start" => begin(app, &mut s, "focus"),
        "break" => begin(app, &mut s, "break"),
        "toggle" if s.phase == "idle" => begin(app, &mut s, "focus"),
        "toggle" if s.running => {
            s.remaining_ms = s.ends_at.saturating_sub(now);
            s.running = false;
        }
        "toggle" => {
            s.ends_at = now + s.remaining_ms;
            s.running = true;
        }
        "stop" => idle(&mut s),
        "skip" if s.phase == "focus" => {
            // Skipping a focus goes straight to its break without counting it.
            idle(&mut s);
            begin(app, &mut s, "break");
        }
        "skip" => idle(&mut s),
        _ => return Err(format!("未知操作：{action}")),
    }
    publish(app, &s);
    Ok(s.clone())
}

pub fn get(app: &AppHandle) -> FocusState {
    app.state::<Focus>().0.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Finished focus sessions per local day for the last `days` days, oldest first.
pub fn stats(app: &AppHandle, days: u32) -> Result<Vec<DayStat>, String> {
    let days = days.clamp(1, 366);
    let today = Local::now().date_naive();
    let first = today - chrono::Days::new(days as u64 - 1);
    let since = Local.from_local_datetime(&first.and_hms_opt(0, 0, 0).unwrap()).earliest().map(|t| t.timestamp_millis()).unwrap_or(0);
    let rows: Vec<(i64, i64)> = app.state::<AppState>().db.with(|c| {
        let mut st = c.prepare("SELECT ended_at, minutes FROM focus_sessions WHERE ended_at >= ?1")?;
        let r = st.query_map([since], |r| Ok((r.get(0)?, r.get(1)?)))?;
        r.collect()
    })?;
    let mut out: Vec<DayStat> = (0..days)
        .map(|i| DayStat { day: (first + chrono::Days::new(i as u64)).format("%Y-%m-%d").to_string(), count: 0, minutes: 0 })
        .collect();
    for (ended, mins) in rows {
        let Some(t) = Local.timestamp_millis_opt(ended).single() else { continue };
        let idx = (t.date_naive() - first).num_days();
        if let Some(d) = usize::try_from(idx).ok().and_then(|i| out.get_mut(i)) {
            d.count += 1;
            d.minutes += mins as u32;
        }
    }
    Ok(out)
}
