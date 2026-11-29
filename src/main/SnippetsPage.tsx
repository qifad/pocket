import { Plus, Save, Search, SearchX, TextQuote, Trash2 } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ConfirmButton } from "../components/ConfirmButton";
import { CopyButton } from "../components/CopyButton";
import { useToast } from "../components/Toast";
import { Expanded, Snippet, api, errMsg, useLive } from "../lib/api";
import { anim, placeIndicator, pop, useFlip } from "../lib/motion";

const VARS: [string, string][] = [["{date}", "日期"], ["{time}", "时间"], ["{datetime}", "日期时间"], ["{clipboard}", "剪贴板"], ["{cursor}", "光标位置"]];
const EMPTY: Snippet = { id: null, keyword: "", name: "", body: "", useCount: 0, updatedAt: 0 };
const same = (a: Snippet, b: Snippet) => a.keyword === b.keyword && a.name === b.name && a.body === b.body;

export function SnippetsPage({ draft, onDraftUsed }: { draft: string | null; onDraftUsed: () => void }) {
  const toast = useToast();
  const [query, setQuery] = useState("");
  const [items] = useLive(() => api.snippetsList(query), [query], ["snippets-changed"]);
  const list = items ?? [];
  const [orig, setOrig] = useState<Snippet>(EMPTY);
  const [form, setForm] = useState<Snippet>(EMPTY);
  const [preview, setPreview] = useState<Expanded | null>(null);
  const rows = useRef<HTMLDivElement>(null);
  const hl = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLTextAreaElement>(null);
  const kw = useRef<HTMLInputElement>(null);
  const editor = useRef<HTMLDivElement>(null);
  const dirty = !same(form, orig);

  const open = (s: Snippet) => {
    setOrig(s);
    setForm(s);
    if (editor.current) anim(editor.current, [{ opacity: 0.4, transform: "translateY(6px)", filter: "blur(3px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "smooth" });
  };
  // Select the first snippet once the list arrives.
  useEffect(() => { if (items && orig === EMPTY && !draft && items[0]) open(items[0]); }, [items]); // eslint-disable-line react-hooks/exhaustive-deps
  // "存为片段" from the clipboard page lands here with a pre-filled body.
  useEffect(() => {
    if (draft == null) return;
    open({ ...EMPTY, body: draft });
    onDraftUsed();
    setTimeout(() => kw.current?.focus(), 50);
  }, [draft]); // eslint-disable-line react-hooks/exhaustive-deps

  useFlip(rows, [items]);
  useLayoutEffect(() => {
    const row = rows.current?.querySelector<HTMLElement>(`[data-key="${form.id}"]`);
    if (hl.current) placeIndicator(hl.current, form.id != null ? row : null);
  }, [form.id, items]);

  useEffect(() => {
    if (!form.body) { setPreview(null); return; }
    const t = setTimeout(() => api.snippetPreview(form.body).then(setPreview).catch(() => {}), 200);
    return () => clearTimeout(t);
  }, [form.body]);

  const save = async (): Promise<boolean> => {
    try {
      const s = await api.snippetSave(form);
      setOrig(s);
      setForm(s);
      toast(`已保存 ;${s.keyword}`, { icon: Save });
      return true;
    } catch (e) {
      toast(errMsg(e), { tone: "error" });
      return false;
    }
  };
  const switchTo = async (s: Snippet) => {
    if (s.id === form.id && form.id != null) return;
    if (dirty && form.body.trim() && !(await save())) return; // keep the user's edits if they can't be saved
    open(s);
  };
  const insertVar = (v: string) => {
    const ta = body.current!;
    const a = ta.selectionStart, b = ta.selectionEnd;
    const next = form.body.slice(0, a) + v + form.body.slice(b);
    setForm({ ...form, body: next });
    requestAnimationFrame(() => { ta.focus(); ta.setSelectionRange(a + v.length, a + v.length); });
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.ctrlKey && e.key.toLowerCase() === "s") { e.preventDefault(); save(); } };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // Render the expansion with a blinking caret where {cursor} lands.
  const pv = preview && (() => {
    const units = [...preview.text];
    let back = preview.cursorBack, cut = units.length;
    while (back > 0 && cut > 0) { cut--; back -= units[cut].length; }
    return form.body.includes("{cursor}")
      ? <>{units.slice(0, cut).join("")}<span className="caret" />{units.slice(cut).join("")}</>
      : <>{preview.text}</>;
  })();

  return (
    <div className="snip-page">
      <div className="list">
        <div className="list-tools">
          <label className="field grow-field"><Search /><input value={query} placeholder="搜索片段" onChange={(e) => setQuery(e.target.value)} /></label>
          <button className="btn icon" title="新建片段" onClick={(e) => { pop(e.currentTarget.querySelector("svg"), 0.6); switchTo({ ...EMPTY }).then(() => kw.current?.focus()); }}><Plus /></button>
        </div>
        <div className="clips scroll">
          <div className="hl" ref={hl} />
          <div ref={rows}>
            {items && !list.length && <div className="clip-empty" data-key="empty">{query ? <><SearchX /><span>没有匹配的片段</span></> : <><TextQuote /><span>还没有片段，点右上角 + 新建</span></>}</div>}
            {list.map((s) => (
              <div key={s.id} data-key={s.id} className={`clip snip ${s.id === form.id ? "active" : ""}`} onClick={() => switchTo(s)}>
                <span className="kw">;{s.keyword}</span>
                <div className="cb"><div className="tx">{s.name}</div><div className="sub">{s.body.replace(/\s+/g, " ").slice(0, 60)}</div></div>
                {s.useCount > 0 && <span className="uses" title="使用次数">{s.useCount}</span>}
              </div>
            ))}
          </div>
        </div>
      </div>

      <div className="editor" ref={editor}>
        <div className="ed-scroll scroll">
          <div className="ed-row">
            <label className="ed-field"><span>关键词</span>
              <span className="field kw-field"><b>;</b><input ref={kw} value={form.keyword} placeholder="date" spellCheck={false}
                onChange={(e) => setForm({ ...form, keyword: e.target.value.replace(/^;/, "").replace(/\s/g, "") })} /></span>
            </label>
            <label className="ed-field grow"><span>名称</span>
              <span className="field"><input value={form.name} placeholder="今天的日期" onChange={(e) => setForm({ ...form, name: e.target.value })} /></span>
            </label>
          </div>
          <label className="ed-field"><span>内容</span>
            <span className="field area"><textarea ref={body} value={form.body} spellCheck={false} placeholder="输入片段内容，可以插入下面的变量"
              onChange={(e) => setForm({ ...form, body: e.target.value })} /></span>
          </label>
          <div className="vars">
            {VARS.map(([v, label]) => <button key={v} className="var" onClick={() => insertVar(v)} title={`插入 ${v}`}><code>{v}</code>{label}</button>)}
          </div>
          <div className="ed-field"><span>预览</span>
            <div className="pv-out">{pv ?? <span className="muted">输入内容后，这里显示实际会粘贴的文字</span>}</div>
          </div>
          <p className="hint">在启动器里输入 <code>;{form.keyword || "关键词"}</code>，按 Enter 就会粘贴到当前窗口。</p>
        </div>
        <div className="pv-foot">
          <button className="btn primary" disabled={!dirty && form.id != null} onClick={save}><Save />{form.id == null ? "创建" : "保存"}</button>
          {form.id != null && <CopyButton label="复制结果" onCopy={() => api.snippetUse(form.id!, false)} />}
          {dirty && <span className="dirty">未保存</span>}
          <div className="grow" />
          {form.id != null && (
            <ConfirmButton className="btn ghost danger" confirmText="确认删除？"
              onConfirm={async () => {
                const gone = form;
                await api.snippetDelete(gone.id!).catch((e) => toast(errMsg(e), { tone: "error" }));
                open(list.find((s) => s.id !== gone.id) ?? EMPTY);
                toast(`已删除 ;${gone.keyword}`, { icon: Trash2, undo: () => { api.snippetSave({ ...gone, id: null }).then(open); } });
              }}><Trash2 />删除</ConfirmButton>
          )}
        </div>
      </div>
    </div>
  );
}
