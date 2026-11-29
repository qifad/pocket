import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

export type NoteColor = "plain" | "yellow" | "green" | "blue" | "pink" | "violet";
export const NOTE_COLORS: NoteColor[] = ["plain", "yellow", "green", "blue", "pink", "violet"];
export interface Note { id: number; title: string; body: string; color: NoteColor; pinned: boolean; createdAt: number; updatedAt: number }
export interface Todo { id: number; text: string; done: boolean; sort: number; dueAt: number | null; remind: boolean; createdAt: number; doneAt: number | null }
export type Phase = "idle" | "focus" | "break" | "long";
export interface FocusState { phase: Phase; running: boolean; endsAt: number; remainingMs: number; totalMs: number; startedAt: number; today: number; cycle: number }
export interface DayStat { day: string; count: number; minutes: number }
export type FocusAction = "start" | "break" | "toggle" | "stop" | "skip";

export const desk = {
  notesList: () => invoke<Note[]>("notes_list"),
  noteCreate: () => invoke<Note>("note_create"),
  noteUpdate: (id: number, patch: Partial<Pick<Note, "title" | "body" | "color" | "pinned">>) => invoke<Note>("note_update", { id, patch }),
  noteDelete: (id: number) => invoke<Note | null>("note_delete", { id }),
  noteRestore: (note: Note) => invoke<void>("note_restore", { note }),

  todosList: () => invoke<Todo[]>("todos_list"),
  todoAdd: (text: string, dueAt: number | null = null, remind = false) => invoke<Todo>("todo_add", { text, dueAt, remind }),
  todoUpdate: (id: number, patch: Partial<Pick<Todo, "text" | "done" | "dueAt" | "remind">>) => invoke<Todo>("todo_update", { id, patch }),
  todoDelete: (id: number) => invoke<Todo | null>("todo_delete", { id }),
  todoRestore: (todo: Todo) => invoke<void>("todo_restore", { todo }),
  todosReorder: (ids: number[]) => invoke<void>("todos_reorder", { ids }),
  todosClearDone: () => invoke<number>("todos_clear_done"),

  focusGet: () => invoke<FocusState>("focus_get"),
  focusControl: (action: FocusAction) => invoke<FocusState>("focus_control", { action }),
  focusStats: (days: number) => invoke<DayStat[]>("focus_stats", { days }),

  widgetToggle: () => invoke<void>("widget_toggle"),
  widgetHide: () => invoke<void>("widget_hide"),
  widgetResize: (width: number, height: number) => invoke<boolean>("widget_resize", { width, height }),
};

function useListed<T>(load: () => Promise<T>, event: string): [T | null, (v: T) => void] {
  const [v, setV] = useState<T | null>(null);
  useEffect(() => {
    let alive = true;
    const go = () => load().then((d) => alive && setV(d)).catch(() => {});
    go();
    const un = listen(event, go);
    return () => { alive = false; un.then((f) => f()); };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  return [v, setV];
}

/** Every window shares one source of truth; changes anywhere arrive as events. */
export const useNotes = () => useListed(desk.notesList, "notes-changed");
export const useTodos = () => useListed(desk.todosList, "todos-changed");

export function useFocus(): FocusState | null {
  const [s, setS] = useState<FocusState | null>(null);
  useEffect(() => {
    desk.focusGet().then(setS);
    const un = listen<FocusState>("focus-state", (e) => setS(e.payload));
    return () => { un.then((f) => f()); };
  }, []);
  return s;
}

/** Milliseconds left in the current phase, re-rendering every second while running. */
export function useRemaining(s: FocusState | null): number {
  const [, tick] = useState(0);
  useEffect(() => {
    if (!s?.running) return;
    const t = setInterval(() => tick((n) => n + 1), 250);
    return () => clearInterval(t);
  }, [s?.running, s?.endsAt]);
  if (!s) return 0;
  return s.running ? Math.max(0, s.endsAt - Date.now()) : s.remainingMs;
}

export const fmtClock = (ms: number) => {
  const s = Math.ceil(ms / 1000);
  return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
};

export const PHASE_LABEL: Record<Phase, string> = { idle: "专注", focus: "专注中", break: "休息中", long: "长休息" };

const DAY = 86_400_000;
const startOfDay = (t: number) => { const d = new Date(t); d.setHours(0, 0, 0, 0); return d.getTime(); };

/** "今天 18:00", "明天", "周五", "3月4日"; `soon` when due within a day or overdue. */
export function dueLabel(dueAt: number, now = Date.now()): { text: string; soon: boolean; overdue: boolean } {
  const days = Math.round((startOfDay(dueAt) - startOfDay(now)) / DAY);
  const d = new Date(dueAt);
  const hasTime = d.getHours() !== 23 || d.getMinutes() !== 59;
  const hm = hasTime ? ` ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}` : "";
  const text = days === 0 ? `今天${hm}` : days === 1 ? `明天${hm}` : days === -1 ? `昨天${hm}`
    : days > 1 && days < 7 ? `周${"日一二三四五六"[d.getDay()]}${hm}` : `${d.getMonth() + 1}月${d.getDate()}日${hm}`;
  return { text, soon: dueAt - now < DAY, overdue: dueAt < now };
}

/** End of a day (23:59) means "due that day" without a specific time. */
export const endOfDay = (offsetDays: number) => { const d = new Date(); d.setDate(d.getDate() + offsetDays); d.setHours(23, 59, 0, 0); return d.getTime(); };

/** Quick due dates typed at the end of a new todo: "买牛奶 明天", "交报告 周五 18:00", "开会 15:30". */
export function parseDue(input: string): { text: string; dueAt: number | null } {
  const m = input.match(/\s+(今天|明天|后天|周[一二三四五六日天])?\s*(\d{1,2}[:：]\d{2})?\s*$/);
  if (!m || (!m[1] && !m[2])) return { text: input.trim(), dueAt: null };
  const d = new Date();
  if (m[1] === "明天") d.setDate(d.getDate() + 1);
  else if (m[1] === "后天") d.setDate(d.getDate() + 2);
  else if (m[1]?.startsWith("周")) {
    const want = "日一二三四五六天".indexOf(m[1][1]) % 7;
    let add = (want - d.getDay() + 7) % 7;
    if (add === 0) add = 7;
    d.setDate(d.getDate() + add);
  }
  if (m[2]) {
    const [h, mi] = m[2].split(/[:：]/).map(Number);
    if (h > 23 || mi > 59) return { text: input.trim(), dueAt: null };
    d.setHours(h, mi, 0, 0);
    // A bare time already past today means tomorrow.
    if (!m[1] && d.getTime() < Date.now()) d.setDate(d.getDate() + 1);
  } else d.setHours(23, 59, 0, 0);
  const text = input.slice(0, m.index).trim();
  return text ? { text, dueAt: d.getTime() } : { text: input.trim(), dueAt: null };
}
