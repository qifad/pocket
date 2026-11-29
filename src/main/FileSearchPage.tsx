import { Copy, CornerDownLeft, FolderOpen, FolderSearch, HardDrive, Loader, RotateCw, Search, SearchX } from "lucide-react";
import { KeyboardEvent, ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Roll } from "../components/Roll";
import { useToast } from "../components/Toast";
import { FileHit, api, errMsg, useIndexStatus } from "../lib/api";
import { fmtBytes, relTime } from "../lib/clip";
import { fileIcon, parentDir } from "../lib/files";
import { placeIndicator, pop, useFlip } from "../lib/motion";

function highlight(text: string, q: string): ReactNode {
  const term = q.split(/\s+/).find((t) => t && !t.includes(":") && !t.startsWith("*."));
  const i = term ? text.toLowerCase().indexOf(term.toLowerCase()) : -1;
  if (i < 0 || !term) return text;
  return <>{text.slice(0, i)}<b>{text.slice(i, i + term.length)}</b>{text.slice(i + term.length)}</>;
}

export function FileSearchPage() {
  const toast = useToast();
  const status = useIndexStatus();
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<FileHit[] | null>(null);
  const [took, setTook] = useState<number | null>(null);
  const [sel, setSel] = useState(0);
  const rows = useRef<HTMLDivElement>(null);
  const hl = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => { input.current?.focus(); }, []);
  useEffect(() => {
    if (!query.trim()) { setHits(null); setTook(null); return; }
    let alive = true;
    const t = setTimeout(() => {
      const t0 = performance.now();
      api.filesSearch(query, 60).then((h) => { if (alive) { setHits(h); setTook(performance.now() - t0); setSel(0); } });
    }, 80);
    return () => { alive = false; clearTimeout(t); };
  }, [query, status?.builtAt]);

  const list = hits ?? [];
  const cur = list[Math.min(sel, list.length - 1)];
  useFlip(rows, [hits]);
  useLayoutEffect(() => {
    const row = rows.current?.querySelectorAll<HTMLElement>(".frow")[sel];
    if (hl.current) placeIndicator(hl.current, row);
    row?.scrollIntoView({ block: "nearest" });
  }, [sel, hits]);

  const act = async (fn: (p: string) => Promise<void>, f = cur, msg?: string) => {
    if (!f) return;
    try { await fn(f.path); if (msg) toast(msg); } catch (e) { toast(errMsg(e), { tone: "error" }); }
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(0, Math.min(list.length - 1, s + (e.key === "ArrowDown" ? 1 : -1)))); }
    else if (e.key === "Enter") { e.preventDefault(); act(e.ctrlKey ? api.fileReveal : api.fileOpen); }
    else if (e.key.toLowerCase() === "c" && e.ctrlKey && e.shiftKey) { e.preventDefault(); act(api.fileCopyPath, cur, "已复制路径"); }
  };

  const scanning = status?.state === "scanning";
  return (
    <div className="fs-page" onKeyDown={onKey}>
      <div className="fs-head">
        <div className={`fs-status ${scanning ? "busy" : ""}`}>
          <span className="fs-orb">{scanning || status?.state === "loading" ? <Loader className="spin" /> : <HardDrive />}</span>
          <div className="fs-st">
            <div className="fs-count">
              {scanning ? <>正在建立索引 · 已扫描 <Roll value={(status?.scanned ?? 0).toLocaleString()} /> 项</>
                : status?.state === "loading" ? "正在载入索引…"
                : <>已索引 <Roll value={(status?.count ?? 0).toLocaleString()} /> 个文件和文件夹</>}
            </div>
            <div className="fs-sub">
              {status?.roots.join("  ")}
              {status && status.builtAt > 0 && ` · 更新于${relTime(status.builtAt)}`}
              {status && status.changes > 0 && ` · 之后有 ${status.changes} 处变化已同步`}
            </div>
          </div>
          {scanning && <div className="fs-bar"><span /></div>}
          <button className="btn" disabled={scanning} onClick={(e) => { pop(e.currentTarget.querySelector("svg"), 0.7); api.indexRebuild(); }}><RotateCw />重建索引</button>
        </div>
        <label className="field fs-field">
          <Search />
          <input ref={input} value={query} placeholder="输入文件名，支持拼音首字母、多个关键词、ext:png、folder:" onChange={(e) => setQuery(e.target.value)} spellCheck={false} />
          {took != null && <span className="fs-took">{list.length} 个结果 · {Math.round(took)} ms</span>}
        </label>
      </div>
      <div className="fs-list scroll">
        <div className="hl" ref={hl} />
        <div ref={rows}>
          {!query.trim() && (
            <div className="clip-empty" data-key="hint"><FolderSearch /><span>在整台电脑里按文件名搜索；也可以在启动器里直接输入，或用 f 前缀只搜文件。</span></div>
          )}
          {query.trim() && hits && !list.length && <div className="clip-empty" data-key="none"><SearchX /><span>没有找到「{query}」</span></div>}
          {list.map((f, i) => {
            const Icon = fileIcon(f.name, f.isDir);
            return (
              <div key={f.path} data-key={f.path} className={`frow ${i === sel ? "active" : ""}`} onClick={() => setSel(i)} onDoubleClick={() => act(api.fileOpen, f)}>
                <span className="ic"><Icon /></span>
                <div className="fmain"><div className="fname">{highlight(f.name, query)}</div><div className="fpath" title={f.path}>{parentDir(f.path)}</div></div>
                <span className="fmeta">{f.isDir ? "文件夹" : fmtBytes(f.size)}</span>
                <span className="fmeta">{f.modified ? relTime(f.modified) : ""}</span>
                <span className="factions">
                  <button className="btn ghost icon" title="打开（Enter）" onClick={(e) => { e.stopPropagation(); act(api.fileOpen, f); }}><CornerDownLeft /></button>
                  <button className="btn ghost icon" title="在资源管理器中显示（Ctrl+Enter）" onClick={(e) => { e.stopPropagation(); act(api.fileReveal, f); }}><FolderOpen /></button>
                  <button className="btn ghost icon" title="复制路径（Ctrl+Shift+C）" onClick={(e) => { e.stopPropagation(); act(api.fileCopyPath, f, "已复制路径"); }}><Copy /></button>
                </span>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
