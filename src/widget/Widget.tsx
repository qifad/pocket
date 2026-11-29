import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { ListChecks, Maximize2, Minimize2, Pin, PinOff, Plus, StickyNote, X } from "lucide-react";
import { MouseEvent as RMouseEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Segmented } from "../components/Segmented";
import { useToast } from "../components/Toast";
import { FocusTimer, Ring } from "../desk/FocusTimer";
import { NoteEditor, noteTitle } from "../desk/NoteEditor";
import { TodoList } from "../desk/TodoList";
import { applyTheme, errMsg, useSettings } from "../lib/api";
import { desk, fmtClock, useFocus, useNotes, useRemaining, useTodos } from "../lib/desk";
import { anim, useFlip } from "../lib/motion";

type Tab = "note" | "todo";
/** Room around the card for its shadow (the window itself is transparent). */
const PAD = 14;

const load = <T,>(k: string, d: T): T => { try { const v = localStorage.getItem(k); return v ? (JSON.parse(v) as T) : d; } catch { return d; } };
const store = (k: string, v: unknown) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* ignore */ } };

export function Widget() {
  const [settings, update] = useSettings();
  const toast = useToast();
  const [tab, setTab] = useState<Tab>(() => load("widget.tab", "todo"));
  const [collapsed, setCollapsed] = useState<boolean>(() => load("widget.collapsed", false));
  const [right, setRight] = useState(true);
  const [todos] = useTodos();
  const focus = useFocus();
  const left = useRemaining(focus);
  const shell = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const animating = useRef(false);

  useEffect(() => { if (settings) applyTheme(settings.theme); }, [settings?.theme]); // eslint-disable-line react-hooks/exhaustive-deps

  // Keep the OS window wrapped tightly around the card (except mid-animation).
  const fit = () => {
    const el = shell.current;
    if (!el || animating.current) return;
    const r = el.getBoundingClientRect();
    desk.widgetResize(Math.ceil(r.width) + PAD * 2, Math.ceil(r.height) + PAD * 2).then(setRight).catch(() => {});
  };
  useLayoutEffect(() => {
    const el = shell.current;
    if (!el) return;
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Entrance each time the widget is shown.
  useEffect(() => {
    const un = listen("widget-shown", () => {
      if (shell.current) anim(shell.current, [{ opacity: 0, transform: "scale(.92) translateY(-8px)", filter: "blur(6px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "bouncy" });
    });
    return () => { un.then((f) => f()); };
  }, []);

  /** Card ⇄ capsule: the shell morphs between the two sizes; the window follows. */
  const setFold = (c: boolean) => {
    const s = shell.current;
    if (!s || c === collapsed) return;
    const r0 = s.getBoundingClientRect();
    animating.current = true;
    s.getAnimations().forEach((a) => a.cancel());
    s.classList.toggle("collapsed", c);
    const r1 = s.getBoundingClientRect();
    s.classList.toggle("collapsed", collapsed);
    setCollapsed(c);
    store("widget.collapsed", c);
    const grow = r1.width > r0.width;
    // Growing: enlarge the window first so the animation has room. Shrinking: after.
    const resize = () => desk.widgetResize(Math.ceil(r1.width) + PAD * 2, Math.ceil(r1.height) + PAD * 2).then(setRight);
    (grow ? resize() : Promise.resolve()).then(() => {
      const a = anim(s, [
        { width: `${r0.width}px`, height: `${r0.height}px`, borderRadius: c ? "18px" : "999px" },
        { width: `${r1.width}px`, height: `${r1.height}px`, borderRadius: c ? "999px" : "18px" },
      ], { ease: c ? "smooth" : "bouncy" });
      const inner = s.querySelector(c ? ".w-pill" : ".w-card");
      if (inner) anim(inner, [{ opacity: 0, filter: "blur(8px)", transform: "scale(.94)" }, { opacity: 1, filter: "blur(0)", transform: "none" }], { ease: "smooth", delay: 80 });
      a.finished.finally(() => {
        animating.current = false;
        if (!grow) resize();
      });
    });
  };

  // Capsule: a click expands it, a drag moves the window.
  const pillDown = (e: RMouseEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    const x0 = e.screenX, y0 = e.screenY;
    const move = (ev: MouseEvent) => {
      if (Math.abs(ev.screenX - x0) + Math.abs(ev.screenY - y0) > 4) { cleanup(); getCurrentWindow().startDragging(); }
    };
    const up = () => { cleanup(); setFold(false); };
    const cleanup = () => { window.removeEventListener("mousemove", move); window.removeEventListener("mouseup", up); };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };

  const switchTab = (t: Tab, dir: number) => {
    setTab(t);
    store("widget.tab", t);
    const el = body.current;
    if (el) anim(el, [{ opacity: 0, transform: `translateX(${14 * dir}px)`, filter: "blur(3px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "smooth" });
  };

  const openCount = todos?.filter((t) => !t.done).length ?? 0;
  const timing = focus && focus.phase !== "idle";
  const opacity = settings?.widgetOpacity ?? 100;

  return (
    <div className={`w-root ${right ? "right" : ""}`} style={{ padding: PAD, ["--w-alpha" as string]: `${opacity}%` }}>
      <div className={`w-shell ${collapsed ? "collapsed" : ""}`} ref={shell}>
        <div className="w-card">
          <div className="w-head" data-tauri-drag-region>
            <Segmented value={tab} onChange={switchTab}
              options={[{ value: "note", label: "便签", icon: <StickyNote /> }, { value: "todo", label: openCount ? `待办 ${openCount}` : "待办", icon: <ListChecks /> }]} />
            <span className="w-tools">
              <button className="btn ghost icon" title={settings?.widgetOnTop ? "取消置顶" : "置顶"}
                onClick={() => update({ widgetOnTop: !settings?.widgetOnTop }).catch((e) => toast(errMsg(e), { tone: "error" }))}>
                {settings?.widgetOnTop ? <Pin /> : <PinOff />}
              </button>
              <button className="btn ghost icon" title="折叠成胶囊" onClick={() => setFold(true)}><Minimize2 /></button>
              <button className="btn ghost icon" title="隐藏（Alt+Shift+N 再次打开）" onClick={() => desk.widgetHide()}><X /></button>
            </span>
          </div>
          <div className="w-body" ref={body}>
            {tab === "todo" ? <TodoList todos={todos} compact /> : <NotesPane />}
          </div>
          <FocusTimer s={focus} focusMinutes={settings?.focusMinutes ?? 25} />
        </div>
        <div className="w-pill" onMouseDown={pillDown}>
          {timing ? <Ring s={focus} left={left} size={22} /> : <ListChecks className="pill-ic" />}
          <span className="time">{timing ? fmtClock(left) : `${openCount} 项待办`}</span>
          {timing && <span className="muted">· {openCount} 项待办</span>}
          <button className="btn ghost icon" title="展开" onClick={() => setFold(false)}><Maximize2 /></button>
        </div>
      </div>
    </div>
  );
}

/** Note chips across the top, the selected note below. */
function NotesPane() {
  const [notes] = useNotes();
  const toast = useToast();
  const [sel, setSel] = useState<number | null>(() => load("widget.note", null));
  const chips = useRef<HTMLDivElement>(null);
  useFlip(chips, [notes?.map((n) => n.id).join(",")]);
  const cur = notes?.find((n) => n.id === sel) ?? notes?.[0] ?? null;
  const pick = (id: number) => { setSel(id); store("widget.note", id); };
  const create = async () => {
    try { const n = await desk.noteCreate(); pick(n.id); } catch (e) { toast(errMsg(e), { tone: "error" }); }
  };
  if (!notes) return null;
  return (
    <div className="notes-pane">
      <div className="note-chips" ref={chips}>
        {notes.map((n) => (
          <button key={n.id} data-key={n.id} className={`note-chip c-${n.color} ${cur?.id === n.id ? "on" : ""}`} onClick={() => pick(n.id)}>
            {n.pinned && <Pin />}{noteTitle(n)}
          </button>
        ))}
        <button className="note-chip add" title="新建便签" onClick={create}><Plus /></button>
      </div>
      {cur ? <NoteEditor key={cur.id} note={cur} compact onDeleted={() => setSel(null)} />
        : <div className="todo-empty">还没有便签。<button className="link" onClick={create}>新建一张</button></div>}
    </div>
  );
}
