import { getCurrentWindow } from "@tauri-apps/api/window";
import { Languages, ScanText, Search, SearchX, Trash2 } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ConfirmButton } from "../components/ConfirmButton";
import { CopyButton } from "../components/CopyButton";
import { useToast } from "../components/Toast";
import { OcrHistoryItem, Settings, accelText, api, errMsg, useLive } from "../lib/api";
import { assetUrl, relTime } from "../lib/clip";
import { anim, placeIndicator, useFlip } from "../lib/motion";

export function OcrPage({ settings }: { settings: Settings }) {
  const toast = useToast();
  const [query, setQuery] = useState("");
  const [items] = useLive(() => api.ocrHistory(query), [query], ["ocr-history-changed"]);
  const list = items ?? [];
  const [selId, setSelId] = useState<number | null>(null);
  const idx = Math.max(0, list.findIndex((h) => h.id === selId));
  const cur: OcrHistoryItem | undefined = list[idx];
  const rows = useRef<HTMLDivElement>(null);
  const hl = useRef<HTMLDivElement>(null);
  const detail = useRef<HTMLDivElement>(null);
  const [busy, setBusy] = useState(false);

  useFlip(rows, [items]);
  useLayoutEffect(() => {
    const row = rows.current?.querySelectorAll<HTMLElement>(".clip")[idx];
    if (hl.current) placeIndicator(hl.current, row);
  }, [idx, items]);
  useLayoutEffect(() => {
    detail.current?.querySelectorAll(":scope > *").forEach((el, n) =>
      anim(el, [{ opacity: 0, transform: "translateY(10px)", filter: "blur(4px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "smooth", delay: n * 45 }));
  }, [cur?.id]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement) return;
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const n = list[Math.max(0, Math.min(list.length - 1, idx + (e.key === "ArrowDown" ? 1 : -1)))];
        if (n) setSelId(n.id);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const shortcut = settings.shortcuts.ocr;
  const newCapture = async () => {
    // Get the main window out of the way so the screenshot shows what's behind it.
    await getCurrentWindow().minimize();
    setTimeout(() => api.ocrStart(), 250);
  };
  const retranslate = async () => {
    if (!cur) return;
    setBusy(true);
    try { await api.translate(cur.text, cur.id); } catch (e) { toast(errMsg(e), { tone: "error" }); }
    setBusy(false);
  };

  return (
    <div className="clip-page">
      <div className="list">
        <div className="list-tools">
          <label className="field grow-field"><Search /><input value={query} placeholder="搜索识别过的文字" onChange={(e) => setQuery(e.target.value)} /></label>
          <button className="btn primary" onClick={newCapture} title={shortcut ? `快捷键 ${accelText(shortcut)}` : undefined}><ScanText />截图</button>
        </div>
        <div className="clips scroll">
          <div className="hl" ref={hl} />
          <div ref={rows}>
            {items && !list.length && (
              <div className="clip-empty" data-key="empty">
                {query ? <><SearchX /><span>没有匹配的记录</span></> : <><ScanText /><span>按 {shortcut ? accelText(shortcut) : "截图按钮"} 框选屏幕上的文字，识别和翻译结果会保存在这里</span></>}
              </div>
            )}
            {list.map((h, i) => (
              <div key={h.id} data-key={h.id} className={`clip ${i === idx ? "active" : ""}`} onClick={() => setSelId(h.id)}>
                <span className="ic has-img">{h.image ? <img src={assetUrl(h.image)} alt="" draggable={false} /> : <ScanText />}</span>
                <div className="cb">
                  <div className="tx">{h.text.replace(/\s+/g, " ").slice(0, 120) || "（没有识别到文字）"}</div>
                  <div className="sub">{h.translation ? h.translation.replace(/\s+/g, " ").slice(0, 60) : "未翻译"} · {relTime(h.createdAt)}</div>
                </div>
                <span />
              </div>
            ))}
          </div>
        </div>
      </div>
      <div className="preview">
        <div className="pv-body scroll" ref={detail} key={cur?.id ?? "none"}>
          {!cur ? <div className="clip-empty"><Languages /><span>没有选中的记录</span></div> : (
            <>
              {cur.image && <div className="shot"><img src={assetUrl(cur.image)} alt="" draggable={false} /></div>}
              <div className="ocr-pair">
                <div className="lbl">原文</div>
                <p className="pv-text">{cur.text || "（没有识别到文字）"}</p>
                <div className="lbl">译文{cur.toLang ? ` · ${cur.toLang}` : ""}</div>
                <p className="pv-text">{cur.translation ?? <span className="muted">还没有翻译</span>}</p>
              </div>
              <dl className="meta"><dt>时间</dt><dd>{new Date(cur.createdAt).toLocaleString("zh-CN")}</dd><dt>尺寸</dt><dd>{cur.width} × {cur.height}</dd></dl>
            </>
          )}
        </div>
        <div className="pv-foot">
          <CopyButton primary label="复制译文" onCopy={() => api.copyText(cur?.translation ?? "")} />
          <CopyButton label="复制原文" onCopy={() => api.copyText(cur?.text ?? "")} />
          <button className="btn" disabled={!cur || busy} onClick={retranslate}><Languages />{busy ? "翻译中…" : "重新翻译"}</button>
          <div className="grow" />
          {cur && (
            <ConfirmButton className="btn ghost danger" confirmText="确认删除？"
              onConfirm={() => { const next = list[idx + 1] ?? list[idx - 1]; setSelId(next?.id ?? null); api.ocrHistoryDelete(cur.id).catch((e) => toast(errMsg(e), { tone: "error" })); }}>
              <Trash2 />删除
            </ConfirmButton>
          )}
        </div>
      </div>
    </div>
  );
}
