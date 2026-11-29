import { openUrl } from "@tauri-apps/plugin-opener";
import { AppWindow, CornerDownLeft, ExternalLink, File, Folder, Inbox, Pause, Pin, Play, Search, SearchX, TextQuote, Trash2, TriangleAlert } from "lucide-react";
import { KeyboardEvent, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { CopyButton } from "../components/CopyButton";
import { Segmented } from "../components/Segmented";
import { useToast } from "../components/Toast";
import { Clip, ClipFilter, FileInfo, Settings, api, errMsg, useLive } from "../lib/api";
import { LOOK_ICON, assetUrl, clipSize, clipTitle, fmtBytes, lookOf, relTime, sourceName } from "../lib/clip";
import { anim, placeIndicator, pop, useFlip } from "../lib/motion";

function useDebounced<T>(v: T, ms: number): T {
  const [d, setD] = useState(v);
  useEffect(() => { const t = setTimeout(() => setD(v), ms); return () => clearTimeout(t); }, [v, ms]);
  return d;
}

const FILTERS: { value: ClipFilter; label: string }[] = [
  { value: "all", label: "全部" }, { value: "text", label: "文本" }, { value: "image", label: "图片" }, { value: "files", label: "文件" }, { value: "pinned", label: "置顶" },
];

export function ClipboardPage({ settings, update, onSaveSnippet }: {
  settings: Settings;
  update: (p: Partial<Settings>) => Promise<Settings>;
  onSaveSnippet: (text: string) => void;
}) {
  const toast = useToast();
  const [filter, setFilter] = useState<ClipFilter>("all");
  const [query, setQuery] = useState("");
  const q = useDebounced(query, 120);
  const [clips] = useLive(() => api.clipsList(q, filter), [q, filter], ["clips-changed"]);
  const list = clips ?? [];
  const [selId, setSelId] = useState<number | null>(null);
  const idx = Math.max(0, list.findIndex((c) => c.id === selId));
  const sel: Clip | undefined = list[idx];
  const dir = useRef(1);
  const scroller = useRef<HTMLDivElement>(null);
  const rows = useRef<HTMLDivElement>(null);
  const hl = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const listBox = useRef<HTMLDivElement>(null);

  useFlip(rows, [clips]);
  useLayoutEffect(() => {
    const row = rows.current?.querySelectorAll<HTMLElement>(".clip")[idx];
    if (hl.current) placeIndicator(hl.current, row, false);
    row?.scrollIntoView({ block: "nearest" });
  }, [idx, clips]);
  // Ctrl+F jumps to search from anywhere on the page.
  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "f") { e.preventDefault(); search.current?.focus(); search.current?.select(); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const select = (i: number) => {
    const c = list[Math.max(0, Math.min(list.length - 1, i))];
    if (!c) return;
    dir.current = Math.sign(i - idx) || 1;
    setSelId(c.id);
  };

  const paste = async (c = sel) => {
    if (!c) return;
    try { await api.clipUse(c.id, true); } catch (e) { toast(errMsg(e), { tone: "error" }); }
  };
  const togglePin = async (c = sel, btn?: HTMLElement | null) => {
    if (!c) return;
    pop(btn?.querySelector("svg"), 0.7);
    await api.clipSetPinned(c.id, !c.pinned).catch((e) => toast(errMsg(e), { tone: "error" }));
  };
  const remove = async (c = sel) => {
    if (!c) return;
    const row = rows.current?.querySelector<HTMLElement>(`[data-key="${c.id}"]`);
    if (row) await anim(row, [{ opacity: 1, transform: "none", filter: "blur(0)" }, { opacity: 0, transform: "translateX(-24px) scale(.97)", filter: "blur(3px)" }], { ease: "in", dur: 170, fill: "forwards" }).finished;
    const next = list[idx + 1] ?? list[idx - 1];
    setSelId(next?.id ?? null);
    try {
      const gone = await api.clipDelete(c.id);
      if (gone) toast("已删除 1 条记录", { icon: Trash2, undo: () => { api.clipRestore(gone).then(() => setSelId(gone.id)); } });
    } catch (e) {
      toast(errMsg(e), { tone: "error" });
    }
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.target instanceof HTMLInputElement && !["ArrowDown", "ArrowUp", "Enter"].includes(e.key)) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); select(idx + (e.key === "ArrowDown" ? 1 : -1)); listBox.current?.focus(); }
    else if (e.key === "Enter") { e.preventDefault(); paste(); }
    else if (e.key === "Delete") { e.preventDefault(); remove(); }
    else if (e.key.toLowerCase() === "p" && e.ctrlKey) { e.preventDefault(); togglePin(); }
  };

  const paused = settings.clipboardPaused;
  return (
    <div className="clip-page" onKeyDown={onKey}>
      <div className="list" ref={listBox} tabIndex={-1}>
        <div className="list-tools">
          <label className="field grow-field"><Search /><input ref={search} value={query} placeholder="搜索剪贴板" onChange={(e) => setQuery(e.target.value)} />
            {!query && <span className="kbd">Ctrl F</span>}</label>
          <button className={`btn ghost icon ${paused ? "done" : ""}`} title={paused ? "继续记录" : "暂停记录"}
            onClick={() => update({ clipboardPaused: !paused }).then(() => toast(paused ? "已继续记录剪贴板" : "已暂停记录剪贴板", { icon: paused ? Play : Pause }))}>
            <span className="swap"><Pause className="a" /><Play className="b" /></span>
          </button>
        </div>
        <div className="list-tools sub">
          <Segmented value={filter} options={FILTERS} onChange={(v) => { setFilter(v); setSelId(null); }} />
        </div>
        {paused && <div className="paused-bar"><Pause />已暂停记录，新的复制不会保存<button onClick={() => update({ clipboardPaused: false })}>继续</button></div>}
        <div className="clips scroll" ref={scroller}>
          <div className="hl" ref={hl} />
          <div ref={rows}>
            {clips && !list.length && (
              <div className="clip-empty" data-key="empty">
                {q || filter !== "all" ? <><SearchX /><span>没有匹配的记录</span></> : <><Inbox /><span>复制任意内容，它就会出现在这里</span></>}
              </div>
            )}
            {list.map((c, i) => <ClipRow key={c.id} clip={c} active={i === idx} onClick={() => { select(i); listBox.current?.focus(); }} onDoubleClick={() => paste(c)} />)}
          </div>
        </div>
      </div>
      <div className="preview">
        <ClipPreview clip={sel} dir={dir.current} />
        <div className="pv-foot">
          <button className="btn primary" disabled={!sel} onClick={() => paste()} title="切回上一个窗口并粘贴（Enter）"><CornerDownLeft />粘贴</button>
          <CopyButton onCopy={() => (sel ? api.clipUse(sel.id, false) : Promise.resolve())} />
          {sel?.kind === "text" && <button className="btn" onClick={() => sel.text && onSaveSnippet(sel.text)}><TextQuote />存为片段</button>}
          <div className="grow" />
          <button className={`btn ghost icon pin-btn ${sel?.pinned ? "on" : ""}`} disabled={!sel} title="置顶（Ctrl+P）" onClick={(e) => togglePin(sel, e.currentTarget)}><Pin /></button>
          <button className="btn ghost icon del-btn" disabled={!sel} title="删除（Delete）" onClick={() => remove()}><Trash2 /></button>
        </div>
      </div>
    </div>
  );
}

function ClipRow({ clip: c, active, onClick, onDoubleClick }: { clip: Clip; active: boolean; onClick: () => void; onDoubleClick: () => void }) {
  const look = lookOf(c);
  const Icon = LOOK_ICON[look];
  return (
    <div className={`clip ${active ? "active" : ""}`} data-key={c.id} onClick={onClick} onDoubleClick={onDoubleClick}>
      <span className="ic"><Icon /></span>
      <div className="cb">
        {c.kind === "image"
          ? <img className="ithumb" src={assetUrl(c.thumb)} alt="" draggable={false} />
          : <div className={`tx ${look === "code" ? "mono" : ""}`}>{clipTitle(c)}</div>}
        <div className="sub">{c.pinned && <Pin />}{sourceName(c.source)} · {relTime(c.createdAt)}{c.copyCount > 1 && ` · ${c.copyCount} 次`}</div>
      </div>
      <span className="kbd k"><CornerDownLeft /></span>
    </div>
  );
}

function ClipPreview({ clip: c, dir }: { clip?: Clip; dir: number }) {
  const body = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    body.current?.querySelectorAll(":scope > *").forEach((el, n) =>
      anim(el, [{ opacity: 0, transform: `translateY(${12 * dir}px)`, filter: "blur(4px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "smooth", delay: n * 45 }));
  }, [c?.id]); // eslint-disable-line react-hooks/exhaustive-deps
  if (!c) return <div className="pv-body" ref={body}><div className="clip-empty"><Inbox /><span>没有选中的内容</span></div></div>;
  const look = lookOf(c);
  return (
    <div className="pv-body scroll" ref={body}>
      {look === "image" && <div className="shot"><img src={assetUrl(c.image)} alt="" draggable={false} /></div>}
      {look === "files" && <FilesPreview paths={(c.text ?? "").split("\n")} />}
      {look === "link" && <LinkPreview url={(c.text ?? "").trim()} />}
      {look === "code" && <div className="code"><div className="code-h"><span>代码</span><span>{clipSize(c)}</span></div><pre>{c.text}</pre></div>}
      {look === "text" && <p className="pv-text">{c.text}</p>}
      <dl className="meta">
        <dt>来源</dt><dd><AppWindow />{sourceName(c.source)}</dd>
        <dt>时间</dt><dd title={new Date(c.createdAt).toLocaleString("zh-CN")}>{relTime(c.createdAt)}</dd>
        <dt>大小</dt><dd>{clipSize(c)}</dd>
        <dt>复制次数</dt><dd>{c.copyCount}</dd>
      </dl>
    </div>
  );
}

function FilesPreview({ paths }: { paths: string[] }) {
  const [infos, setInfos] = useState<FileInfo[] | null>(null);
  const key = paths.join("\n");
  useEffect(() => { api.fileInfos(paths).then(setInfos); }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className="files">
      {(infos ?? paths.map((p) => ({ path: p, name: p.split(/[\\/]/).pop() ?? p, exists: true, isDir: false, size: 0 }))).map((f) => (
        <div key={f.path} className={f.exists ? "" : "missing"} title={f.path}>
          {f.isDir ? <Folder /> : <File />}
          <span className="fn">{f.name}</span>
          <span className="fs">{!f.exists ? <><TriangleAlert />已不存在</> : f.isDir ? "文件夹" : fmtBytes(f.size)}</span>
        </div>
      ))}
    </div>
  );
}

function LinkPreview({ url }: { url: string }) {
  const host = useMemo(() => { try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return url; } }, [url]);
  return (
    <div className="linkcard">
      <span className="fav">{host.slice(0, 1).toUpperCase()}</span>
      <div className="lk"><div>{host}</div><div className="u">{url}</div></div>
      <button className="btn" onClick={() => openUrl(url)}><ExternalLink />打开</button>
    </div>
  );
}
