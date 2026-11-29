import { Bell, BellOff, CalendarClock, GripVertical, Plus, X } from "lucide-react";
import { KeyboardEvent, PointerEvent as RPointerEvent, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useToast } from "../components/Toast";
import { errMsg } from "../lib/api";
import { Todo, desk, dueLabel, endOfDay, parseDue } from "../lib/desk";
import { anim, pop, useFlip } from "../lib/motion";

const TICK = <svg viewBox="0 0 16 16"><path d="M3.5 8.5l3 3 6-7" /></svg>;
/** How long a just-checked item stays in place before sinking to the finished group. */
const SETTLE_MS = 650;

export function Check({ on, onClick, round = true }: { on: boolean; onClick: () => void; round?: boolean }) {
  const ref = useRef<HTMLButtonElement>(null);
  return (
    <button ref={ref} className={`cbx ${round ? "round" : ""} ${on ? "on" : ""}`} role="checkbox" aria-checked={on}
      onClick={(e) => { e.stopPropagation(); pop(ref.current, 0.7); onClick(); }}>{TICK}</button>
  );
}

/**
 * Todo list shared by the widget and the main window: add with natural due dates
 * ("交报告 周五 18:00"), check off, drag to reorder, edit inline, due dates and reminders.
 */
export function TodoList({ todos, compact = false }: { todos: Todo[] | null; compact?: boolean }) {
  const toast = useToast();
  const [view, setView] = useState<Todo[]>(todos ?? []);
  const viewRef = useRef(view);
  viewRef.current = view;
  const holdUntil = useRef(0);
  const list = useRef<HTMLDivElement>(null);
  const [draft, setDraft] = useState("");
  const [editing, setEditing] = useState<number | null>(null);
  const [menu, setMenu] = useState<number | null>(null);
  const drag = useRef<{ id: number; y0: number; y: number; grab: number; started: boolean; pointer: number } | null>(null);
  const [dragId, setDragId] = useState<number | null>(null);

  // Server order wins, except right after a check-off so the tick and strike-through play first.
  useEffect(() => {
    if (!todos) return;
    const wait = holdUntil.current - Date.now();
    if (wait <= 0 || drag.current) { if (!drag.current) setView(todos); return; }
    const t = setTimeout(() => setView(todos), wait);
    return () => clearTimeout(t);
  }, [todos]);
  useFlip(list, [view.map((t) => `${t.id}:${t.done}`).join(","), todos === null]);

  const open = view.filter((t) => !t.done).length;
  const preview = useMemo(() => parseDue(draft), [draft]);

  const add = async () => {
    const { text, dueAt } = preview;
    if (!text) return;
    setDraft("");
    const timed = dueAt != null && (new Date(dueAt).getHours() !== 23 || new Date(dueAt).getMinutes() !== 59);
    try { await desk.todoAdd(text, dueAt, timed); } catch (e) { toast(errMsg(e), { tone: "error" }); }
  };

  const toggle = (t: Todo) => {
    holdUntil.current = Date.now() + SETTLE_MS;
    setView((v) => v.map((x) => (x.id === t.id ? { ...x, done: !x.done } : x)));
    desk.todoUpdate(t.id, { done: !t.done }).catch((e) => toast(errMsg(e), { tone: "error" }));
  };

  const remove = (t: Todo, row: HTMLElement | null) => {
    const go = async () => {
      try {
        const gone = await desk.todoDelete(t.id);
        if (gone) toast("已删除待办", { undo: () => desk.todoRestore(gone) });
      } catch (e) { toast(errMsg(e), { tone: "error" }); }
    };
    if (!row) return go();
    const h = row.offsetHeight;
    anim(row, [{ height: `${h}px`, opacity: 1, transform: "none" }, { height: "0px", paddingTop: "0px", paddingBottom: "0px", opacity: 0, transform: "translateX(24px)" }],
      { ease: "in", dur: 220, fill: "forwards" }).finished.then(go);
  };

  const saveText = (t: Todo, text: string) => {
    setEditing(null);
    const s = text.trim();
    if (!s || s === t.text) return;
    setView((v) => v.map((x) => (x.id === t.id ? { ...x, text: s } : x)));
    desk.todoUpdate(t.id, { text: s }).catch((e) => toast(errMsg(e), { tone: "error" }));
  };

  const setDue = (t: Todo, dueAt: number | null, remind?: boolean) => {
    setMenu(null);
    const timed = dueAt != null && (new Date(dueAt).getHours() !== 23 || new Date(dueAt).getMinutes() !== 59);
    desk.todoUpdate(t.id, { dueAt, remind: remind ?? timed }).catch((e) => toast(errMsg(e), { tone: "error" }));
  };

  // Pointer drag of open items: the row follows the pointer, the others make room (FLIP).
  // Positions come from offsetTop (layout), never getBoundingClientRect: the other rows are
  // mid-FLIP while dragging, and measuring their animated boxes made the target flip-flop.
  const dragRow = () => (drag.current ? list.current?.querySelector<HTMLElement>(`[data-key="${drag.current.id}"]`) ?? null : null);
  /** Pin the dragged row under the pointer, wherever its slot currently is. */
  const placeDragged = () => {
    const d = drag.current, row = dragRow(), l = list.current;
    if (!d?.started || !row || !l) return;
    row.style.transform = `translateY(${d.y - d.grab - (l.getBoundingClientRect().top + row.offsetTop)}px)`;
  };
  useLayoutEffect(placeDragged, [view]); // eslint-disable-line react-hooks/exhaustive-deps

  const onPointerDown = (e: RPointerEvent, t: Todo) => {
    if (t.done || e.button !== 0 || (e.target as HTMLElement).closest("button, input, .due-menu")) return;
    const row = e.currentTarget as HTMLElement;
    drag.current = { id: t.id, y0: e.clientY, y: e.clientY, grab: e.clientY - row.getBoundingClientRect().top, started: false, pointer: e.pointerId };
  };
  const onPointerMove = (e: RPointerEvent) => {
    const d = drag.current;
    if (!d) return;
    d.y = e.clientY;
    if (!d.started) {
      if (Math.abs(e.clientY - d.y0) < 5) return;
      d.started = true;
      setDragId(d.id);
      try { (e.currentTarget as HTMLElement).setPointerCapture(d.pointer); } catch { /* pointer already gone */ }
    }
    placeDragged();
    const row = dragRow(), l = list.current;
    if (!row || !l) return;
    // Centre of the dragged row in list coordinates vs. the layout centres of the others.
    const centre = d.y - d.grab - l.getBoundingClientRect().top + row.offsetHeight / 2;
    const others = [...l.querySelectorAll<HTMLElement>(".todo:not(.done)")].filter((r) => r !== row);
    const idx = others.filter((r) => r.offsetTop + r.offsetHeight / 2 < centre).length;
    setView((v) => {
      const openItems = v.filter((x) => !x.done);
      const from = openItems.findIndex((x) => x.id === d.id);
      if (from < 0 || from === idx) return v;
      const moved = [...openItems];
      const [it] = moved.splice(from, 1);
      moved.splice(idx, 0, it);
      return [...moved, ...v.filter((x) => x.done)];
    });
  };
  const onPointerUp = () => {
    const d = drag.current;
    const row = dragRow();
    drag.current = null;
    if (!d?.started) return;
    setDragId(null);
    // Settle into the slot from wherever the pointer left it.
    if (row) {
      const from = row.style.transform;
      row.style.transform = "";
      if (from) anim(row, [{ transform: from }, { transform: "none" }], { ease: "bouncy" });
    }
    desk.todosReorder(viewRef.current.filter((x) => !x.done).map((x) => x.id)).catch((e) => toast(errMsg(e), { tone: "error" }));
  };

  const onAddKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter" && !e.nativeEvent.isComposing) add();
    if (e.key === "Escape") setDraft("");
  };

  return (
    <div className={`todo-list ${compact ? "compact" : ""}`}>
      <label className="add">
        <Plus />
        <input value={draft} onChange={(e) => setDraft(e.target.value)} onKeyDown={onAddKey} spellCheck={false}
          placeholder={compact ? "添加待办，回车确认" : "添加待办，回车确认。结尾可写「明天」「周五 18:00」"} />
        {preview.dueAt != null && <span className="due-preview"><CalendarClock />{dueLabel(preview.dueAt).text}</span>}
      </label>
      <div className="todos" ref={list} onPointerMove={onPointerMove} onPointerUp={onPointerUp} onPointerCancel={onPointerUp}>
        {view.map((t) => {
          const due = t.dueAt != null ? dueLabel(t.dueAt) : null;
          return (
            <div key={t.id} data-key={t.id} className={`todo ${t.done ? "done" : ""} ${dragId === t.id ? "dragging" : ""}`}
              onPointerDown={(e) => onPointerDown(e, t)}>
              {!compact && !t.done && <GripVertical className="grip" />}
              <Check on={t.done} onClick={() => toggle(t)} />
              {editing === t.id ? (
                <InlineEdit value={t.text} onDone={(s) => saveText(t, s)} />
              ) : (
                <span className="label" onDoubleClick={() => !t.done && setEditing(t.id)} title={t.done ? undefined : "双击编辑"}>{t.text}</span>
              )}
              {due && !t.done && (
                <button className={`due ${due.overdue ? "over" : due.soon ? "soon" : ""}`} onClick={() => setMenu(menu === t.id ? null : t.id)} title="修改截止时间">
                  {t.remind && <Bell />}{due.text}
                </button>
              )}
              {!due && !t.done && <button className="row-btn" title="设置截止时间" onClick={() => setMenu(menu === t.id ? null : t.id)}><CalendarClock /></button>}
              <button className="row-btn del" title="删除" onClick={(e) => remove(t, (e.currentTarget as HTMLElement).closest(".todo"))}><X /></button>
              {menu === t.id && <DueMenu todo={t} onPick={(d, r) => setDue(t, d, r)} onClose={() => setMenu(null)} />}
            </div>
          );
        })}
      </div>
      {todos !== null && view.length === 0 && <div className="todo-empty">没有待办。写下第一件要做的事吧。</div>}
      {todos !== null && open === 0 && view.length > 0 && <div className="todo-empty">全部完成，干得漂亮</div>}
    </div>
  );
}

function InlineEdit({ value, onDone }: { value: string; onDone: (v: string) => void }) {
  const ref = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => { ref.current?.focus(); ref.current?.select(); }, []);
  return (
    <input ref={ref} className="label-edit" defaultValue={value} spellCheck={false}
      onBlur={(e) => onDone(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === "Enter" && !e.nativeEvent.isComposing) (e.target as HTMLInputElement).blur();
        if (e.key === "Escape") { (e.target as HTMLInputElement).value = value; (e.target as HTMLInputElement).blur(); }
      }} />
  );
}

const toLocalInput = (t: number) => {
  const d = new Date(t - new Date(t).getTimezoneOffset() * 60000);
  return d.toISOString().slice(0, 16);
};

function DueMenu({ todo, onPick, onClose }: { todo: Todo; onPick: (dueAt: number | null, remind?: boolean) => void; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (ref.current) anim(ref.current, [{ opacity: 0, transform: "translateY(-6px) scale(.96)" }, { opacity: 1, transform: "none" }], { ease: "bouncy" });
    const away = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) onClose(); };
    const t = setTimeout(() => document.addEventListener("mousedown", away), 0);
    return () => { clearTimeout(t); document.removeEventListener("mousedown", away); };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const next = (dow: number) => { const d = new Date(); d.setDate(d.getDate() + ((dow - d.getDay() + 7) % 7 || 7)); d.setHours(23, 59, 0, 0); return d.getTime(); };
  return (
    <div className="due-menu glass" ref={ref} onPointerDown={(e) => e.stopPropagation()}>
      <div className="due-quick">
        <button onClick={() => onPick(endOfDay(0))}>今天</button>
        <button onClick={() => onPick(endOfDay(1))}>明天</button>
        <button onClick={() => onPick(next(1))}>下周一</button>
        {todo.dueAt != null && <button className="danger" onClick={() => onPick(null)}>清除</button>}
      </div>
      <label className="field">
        <input type="datetime-local" defaultValue={todo.dueAt ? toLocalInput(todo.dueAt) : ""}
          onChange={(e) => { const v = e.target.value; if (v) onPick(new Date(v).getTime(), true); }} />
      </label>
      {todo.dueAt != null && (
        <button className="due-remind" onClick={() => onPick(todo.dueAt, !todo.remind)}>
          {todo.remind ? <><BellOff />关闭提醒</> : <><Bell />到时提醒我</>}
        </button>
      )}
    </div>
  );
}
