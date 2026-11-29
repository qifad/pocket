import { AppWindow, Eraser, ListChecks, Minus, Pin, Plus, StickyNote } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Segmented } from "../components/Segmented";
import { Switch } from "../components/Switch";
import { useToast } from "../components/Toast";
import { FocusTimer } from "../desk/FocusTimer";
import { NoteEditor, noteTitle } from "../desk/NoteEditor";
import { TodoList } from "../desk/TodoList";
import { Settings, accelParts, errMsg } from "../lib/api";
import { DayStat, desk, useFocus, useNotes, useTodos } from "../lib/desk";
import { anim, placeIndicator, useFlip } from "../lib/motion";

type Tab = "note" | "todo";

const ago = (t: number) => {
  if (!t) return "";
  const d = new Date(t), now = new Date();
  if (d.toDateString() === now.toDateString()) return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  return `${d.getMonth() + 1}月${d.getDate()}日`;
};

export function NotesPage({ settings, update }: { settings: Settings; update: (p: Partial<Settings>) => Promise<Settings> }) {
  const [tab, setTab] = useState<Tab>("note");
  const [todos] = useTodos();
  const toast = useToast();
  const body = useRef<HTMLDivElement>(null);
  const done = todos?.filter((t) => t.done).length ?? 0;
  const open = (todos?.length ?? 0) - done;
  const switchTab = (t: Tab, dir: number) => {
    setTab(t);
    if (body.current) anim(body.current, [{ opacity: 0, transform: `translateX(${16 * dir}px)`, filter: "blur(4px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "smooth" });
  };
  const keys = settings.shortcuts.widget;

  return (
    <div className="np">
      <div className="np-main">
        <div className="np-head">
          <Segmented value={tab} onChange={switchTab}
            options={[{ value: "note", label: "便签", icon: <StickyNote /> }, { value: "todo", label: open ? `待办 ${open}` : "待办", icon: <ListChecks /> }]} />
          <span className="np-spacer" />
          {tab === "todo" && done > 0 && (
            <button className="btn ghost" onClick={() => desk.todosClearDone().then((n) => toast(`已清除 ${n} 项已完成的待办`)).catch((e) => toast(errMsg(e), { tone: "error" }))}>
              <Eraser />清除已完成
            </button>
          )}
          <button className="btn" onClick={() => desk.widgetToggle()}>
            <AppWindow />悬浮窗{keys && <span className="np-keys">{accelParts(keys).map((k) => <span key={k} className="kbd">{k}</span>)}</span>}
          </button>
        </div>
        <div className="np-body" ref={body}>
          {tab === "note" ? <NotesTab /> : <div className="np-todos"><TodoList todos={todos} /></div>}
        </div>
      </div>
      <FocusPanel settings={settings} update={update} />
    </div>
  );
}

function NotesTab() {
  const [notes] = useNotes();
  const toast = useToast();
  const [sel, setSel] = useState<number | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const hl = useRef<HTMLDivElement>(null);
  const cur = notes?.find((n) => n.id === sel) ?? notes?.[0] ?? null;
  useFlip(list, [notes?.map((n) => n.id).join(",")]);
  useLayoutEffect(() => {
    const row = list.current?.querySelector<HTMLElement>(`[data-key="${cur?.id}"]`);
    if (hl.current) placeIndicator(hl.current, row);
  }, [cur?.id, notes]);
  const create = async () => {
    try { const n = await desk.noteCreate(); setSel(n.id); } catch (e) { toast(errMsg(e), { tone: "error" }); }
  };
  if (!notes) return null;
  return (
    <div className="np-notes">
      <div className="np-list" ref={list}>
        <div className="hl" ref={hl} />
        <button className="np-new" onClick={create}><Plus />新建便签</button>
        {notes.map((n) => (
          <button key={n.id} data-key={n.id} className={`np-card c-${n.color} ${cur?.id === n.id ? "on" : ""}`} onClick={() => setSel(n.id)}>
            <span className="np-card-t">{n.pinned && <Pin />}{noteTitle(n)}<span className="np-card-time">{ago(n.updatedAt)}</span></span>
            <span className="np-card-b">{n.body.trim().split("\n").filter(Boolean).slice(n.title.trim() ? 0 : 1).join(" ") || "　"}</span>
          </button>
        ))}
      </div>
      <div className="np-editor">
        {cur ? <NoteEditor key={cur.id} note={cur} onDeleted={() => setSel(null)} />
          : <div className="todo-empty">还没有便签。<button className="link" onClick={create}>新建一张</button></div>}
      </div>
    </div>
  );
}

function Stepper({ value, min, max, onChange }: { value: number; min: number; max: number; onChange: (v: number) => void }) {
  return (
    <span className="stepper">
      <button className="row-btn" disabled={value <= min} onClick={() => onChange(Math.max(min, value - (value > 10 ? 5 : 1)))}><Minus /></button>
      <span className="v">{value}</span>
      <button className="row-btn" disabled={value >= max} onClick={() => onChange(Math.min(max, value + (value >= 10 ? 5 : 1)))}><Plus /></button>
    </span>
  );
}

function FocusPanel({ settings, update }: { settings: Settings; update: (p: Partial<Settings>) => Promise<Settings> }) {
  const focus = useFocus();
  const toast = useToast();
  const [stats, setStats] = useState<DayStat[] | null>(null);
  useEffect(() => { desk.focusStats(7).then(setStats).catch(() => {}); }, [focus?.today]);
  const max = Math.max(4, ...(stats?.map((d) => d.count) ?? [0]));
  const week = stats?.reduce((a, d) => a + d.minutes, 0) ?? 0;
  const bars = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    bars.current?.querySelectorAll<HTMLElement>(".bar i").forEach((el, i) =>
      anim(el, [{ transform: "scaleY(0)" }, { transform: "scaleY(1)" }], { ease: "bouncy", delay: 40 * i }));
  }, [stats === null]); // eslint-disable-line react-hooks/exhaustive-deps
  const save = (p: Partial<Settings>) => update(p).catch((e) => toast(errMsg(e), { tone: "error" }));

  return (
    <aside className="np-focus">
      <FocusTimer s={focus} large focusMinutes={settings.focusMinutes} breakMinutes={settings.breakMinutes} />
      <div className="np-stats">
        <div className="np-stat-h"><span>最近 7 天</span><span className="muted">{Math.floor(week / 60) ? `${Math.floor(week / 60)} 小时 ` : ""}{week % 60} 分钟</span></div>
        <div className="bars" ref={bars}>
          {stats?.map((d, i) => (
            <div key={d.day} className={`bar ${i === stats.length - 1 ? "today" : ""}`} title={`${d.day}：${d.count} 个，${d.minutes} 分钟`}>
              <span className="n">{d.count || ""}</span>
              <i style={{ height: `${(d.count / max) * 100}%` }} />
              <span className="d">{i === stats.length - 1 ? "今" : "日一二三四五六"[new Date(d.day).getDay()]}</span>
            </div>
          ))}
        </div>
      </div>
      <div className="np-opts">
        <div className="np-opt"><span>专注时长</span><Stepper value={settings.focusMinutes} min={5} max={180} onChange={(v) => save({ focusMinutes: v })} /><span className="muted">分钟</span></div>
        <div className="np-opt"><span>短休息</span><Stepper value={settings.breakMinutes} min={1} max={60} onChange={(v) => save({ breakMinutes: v })} /><span className="muted">分钟</span></div>
        <div className="np-opt"><span>长休息</span><Stepper value={settings.longBreakMinutes} min={5} max={90} onChange={(v) => save({ longBreakMinutes: v })} /><span className="muted">分钟</span></div>
        <div className="np-opt"><span>每几个专注长休息</span><Stepper value={settings.longBreakEvery} min={2} max={10} onChange={(v) => save({ longBreakEvery: v })} /><span className="muted">个</span></div>
        <div className="np-opt"><span>专注结束自动开始休息</span><Switch checked={settings.focusAutoBreak} label="自动开始休息" onChange={(v) => save({ focusAutoBreak: v })} /></div>
      </div>
    </aside>
  );
}
