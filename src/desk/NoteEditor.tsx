import { Pin, PinOff, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useToast } from "../components/Toast";
import { errMsg } from "../lib/api";
import { NOTE_COLORS, Note, NoteColor, desk } from "../lib/desk";
import { pop, useMorphText } from "../lib/motion";

const SAVE_DELAY = 600;

/**
 * Edits one note in place. Saves after a short pause in typing; while focused it ignores
 * updates from other windows so the caret never jumps.
 */
export function NoteEditor({ note, compact = false, onDeleted }: { note: Note; compact?: boolean; onDeleted?: () => void }) {
  const toast = useToast();
  const [title, setTitle] = useState(note.title);
  const [body, setBody] = useState(note.body);
  const [state, setState] = useState<"saved" | "editing" | "error">("saved");
  const focused = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const latest = useRef({ title, body });
  latest.current = { title, body };
  const label = useRef<HTMLSpanElement>(null);
  const dot = useRef<HTMLSpanElement>(null);
  const text = state === "editing" ? "编辑中…" : state === "error" ? "保存失败" : "已自动保存";
  useMorphText(label, text, { dir: state === "editing" ? 1 : -1 });

  // A different note, or this one changed elsewhere while we are not typing.
  useEffect(() => {
    if (focused.current && timer.current) return;
    setTitle(note.title);
    setBody(note.body);
  }, [note.id, note.title, note.body]); // eslint-disable-line react-hooks/exhaustive-deps

  const flush = async (id = note.id) => {
    clearTimeout(timer.current);
    timer.current = undefined;
    try {
      await desk.noteUpdate(id, latest.current);
      setState("saved");
      pop(dot.current, 0.5);
    } catch (e) {
      setState("error");
      toast(errMsg(e), { tone: "error" });
    }
  };
  // Save what is pending when switching notes or closing.
  useEffect(() => () => { if (timer.current) flush(note.id); }, [note.id]); // eslint-disable-line react-hooks/exhaustive-deps

  const edit = (t: string, b: string) => {
    setTitle(t);
    setBody(b);
    setState("editing");
    clearTimeout(timer.current);
    timer.current = setTimeout(() => flush(), SAVE_DELAY);
  };

  const setColor = (c: NoteColor) => desk.noteUpdate(note.id, { color: c }).catch((e) => toast(errMsg(e), { tone: "error" }));
  const remove = async () => {
    clearTimeout(timer.current);
    timer.current = undefined;
    try {
      const gone = await desk.noteDelete(note.id);
      onDeleted?.();
      if (gone) toast("已删除便签", { undo: () => desk.noteRestore(gone) });
    } catch (e) { toast(errMsg(e), { tone: "error" }); }
  };

  return (
    <div className={`note-editor c-${note.color} ${compact ? "compact" : ""}`}>
      <input className="note-t" value={title} placeholder="标题" spellCheck={false}
        onFocus={() => (focused.current = true)} onBlur={() => { focused.current = false; if (timer.current) flush(); }}
        onChange={(e) => edit(e.target.value, body)} />
      <textarea className="note-ta" value={body} placeholder="写点什么…" spellCheck={false}
        onFocus={() => (focused.current = true)} onBlur={() => { focused.current = false; if (timer.current) flush(); }}
        onChange={(e) => edit(title, e.target.value)} />
      <div className="note-foot">
        <span className={`saved ${state}`}><span className="dot" ref={dot} /><span className="st" ref={label}>{text}</span></span>
        <span className="note-colors">
          {NOTE_COLORS.map((c) => (
            <button key={c} className={`swatch c-${c} ${note.color === c ? "on" : ""}`} title="颜色" onClick={() => setColor(c)} />
          ))}
        </span>
        <button className="row-btn" title={note.pinned ? "取消置顶" : "置顶"} onClick={() => desk.noteUpdate(note.id, { pinned: !note.pinned })}>
          {note.pinned ? <PinOff /> : <Pin />}
        </button>
        <button className="row-btn del" title="删除便签" onClick={remove}><Trash2 /></button>
      </div>
    </div>
  );
}

/** First non-empty line, for lists and chips. */
export const noteTitle = (n: Note) => n.title.trim() || n.body.trim().split("\n")[0]?.slice(0, 40) || "空白便签";
