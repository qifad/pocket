import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Camera, Check, Copy, Download, Languages, Pin, RotateCw, ScanText, TriangleAlert, X } from "lucide-react";
import { MouseEvent as RMouseEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import { CopyButton } from "../components/CopyButton";
import { Switch } from "../components/Switch";
import { OcrResult, Translation, WinRect, api, errMsg, useSettings } from "../lib/api";
import { anim } from "../lib/motion";

type Mode = "ocr" | "shot";
/** wait: hidden · idle: choosing · drag: drawing · adjust: shot selection editable · busy: OCR running · done: OCR card */
type Phase = "wait" | "idle" | "drag" | "adjust" | "busy" | "done";
interface Rect { x: number; y: number; w: number; h: number }
type Handle = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw" | "move";
const CARD_W = 384;
const HANDLES: Handle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

/** Words (or CJK chars) blur-fade in one after another. */
function Reveal({ text, step = 18 }: { text: string; step?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    ref.current?.querySelectorAll(".w").forEach((w, i) =>
      anim(w, [{ opacity: 0, transform: "translateY(5px)", filter: "blur(5px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "smooth", delay: Math.min(i * step, 900) }));
  }, [text, step]);
  const tokens = text.split(/(\n)/).flatMap((part) => (part === "\n" ? ["\n"] : part.match(/[　-鿿＀-￯]|[^\s　-鿿＀-￯]+\s*|\s+/g) ?? []));
  return <div ref={ref} className="ocr-txt">{tokens.map((t, i) => (t === "\n" ? <br key={i} /> : <span key={i} className="w">{t}</span>))}</div>;
}

const contains = (r: Rect, x: number, y: number) => x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h;

export function Capture() {
  useSettings(); // keeps the theme in sync
  const [mode, setMode] = useState<Mode>("ocr");
  const [phase, setPhase] = useState<Phase>("wait");
  const [src, setSrc] = useState("");
  const [nat, setNat] = useState({ w: 1, h: 1 });
  const [wins, setWins] = useState<Rect[]>([]);
  const [rect, setRect] = useState<Rect | null>(null);
  const [hover, setHover] = useState<Rect | null>(null);
  const [cursor, setCursor] = useState({ x: -100, y: -100 });
  const [result, setResult] = useState<OcrResult | null>(null);
  const [tr, setTr] = useState<Translation | null>(null);
  const [trErr, setTrErr] = useState<string | null>(null);
  const [ocrErr, setOcrErr] = useState<string | null>(null);
  const [merge, setMerge] = useState(true);
  const [note, setNote] = useState<string | null>(null);
  /** `prev`: the selection that existed before a new drag started (restored on a stray click). */
  const drag = useRef<{ op: Handle | "new"; sx: number; sy: number; start: Rect; moved: boolean; prev: Rect | null } | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const sel = useRef<HTMLDivElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const [cardPos, setCardPos] = useState({ left: 0, top: 0 });

  const ratio = nat.w / Math.max(1, window.innerWidth);
  const phys = (r: Rect) => [Math.round(r.x * ratio), Math.round(r.y * ratio), Math.max(1, Math.round(r.w * ratio)), Math.max(1, Math.round(r.h * ratio))] as const;
  const source = result ? (merge ? result.merged : result.raw) : "";

  const reset = () => {
    setRect(null); setHover(null); setResult(null); setTr(null); setTrErr(null); setOcrErr(null); setNote(null); drag.current = null;
  };
  const close = () => {
    setPhase("wait");
    reset();
    api.captureClose();
  };

  useEffect(() => {
    const un = listen<{ src: string; width: number; height: number; mode: Mode; windows: WinRect[] }>("capture-start", async (e) => {
      reset();
      const url = convertFileSrc(e.payload.src);
      const img = new Image();
      img.src = url;
      try { await img.decode(); } catch { /* show anyway */ }
      const r = e.payload.width / Math.max(1, window.innerWidth);
      setNat({ w: e.payload.width, h: e.payload.height });
      setWins(e.payload.windows.map((w) => ({ x: w.x / r, y: w.y / r, w: w.w / r, h: w.h / r })));
      setMode(e.payload.mode);
      setSrc(url);
      setPhase("idle");
      requestAnimationFrame(() => requestAnimationFrame(() => {
        api.captureShow();
        const f = root.current?.querySelector(".flash");
        if (f) anim(f, [{ opacity: 0 }, { opacity: 0.4, offset: 0.15 }, { opacity: 0 }], { ease: "out", dur: 380 });
      }));
    });
    return () => { un.then((f) => f()); };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // ---------- OCR ----------
  const translate = async (text: string, id?: number) => {
    setTr(null); setTrErr(null);
    if (!text.trim()) return;
    try { setTr(await api.translate(text, id)); } catch (e) { setTrErr(errMsg(e)); }
  };
  const recognise = async (r: Rect) => {
    setMode("ocr");
    setPhase("busy");
    sel.current?.querySelectorAll("i.hd").forEach((h, i) => anim(h, [{ transform: "scale(0)" }, { transform: "scale(1)" }], { ease: "bouncy", delay: i * 30, fill: "both" }));
    try {
      const res = await api.ocrRecognize(...phys(r));
      setResult(res);
      setPhase("done");
      translate(res.merged, res.id);
    } catch (e) {
      setOcrErr(errMsg(e));
      setPhase("done");
    }
  };

  // ---------- screenshot actions ----------
  const flashNote = (text: string) => new Promise<void>((res) => { setNote(text); setTimeout(res, 650); });
  const shotAction = async (action: "copy" | "save" | "pin") => {
    if (!rect) return;
    try {
      if (action === "pin") {
        const s = await api.shotFinish(...phys(rect), "none");
        const o = (await api.captureOrigin()) ?? [0, 0];
        const [x, y, w, h] = phys(rect);
        await api.ocrPin(s.path, o[0] + x, o[1] + y, w, h);
        close();
      } else {
        const s = await api.shotFinish(...phys(rect), action);
        await flashNote(action === "copy" ? "已复制到剪贴板" : `已保存到 ${s.savedPath ?? ""}`);
        close();
      }
    } catch (e) {
      setNote(errMsg(e));
    }
  };

  // ---------- keyboard ----------
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.preventDefault(); close(); return; }
      if (phase !== "adjust" || !rect) return;
      const k = e.key.toLowerCase();
      if (e.key === "Enter" || (e.ctrlKey && k === "c")) { e.preventDefault(); shotAction("copy"); }
      else if (e.ctrlKey && k === "s") { e.preventDefault(); shotAction("save"); }
      else if (e.key.startsWith("Arrow")) {
        e.preventDefault();
        const d = e.shiftKey ? 10 : 1;
        const dx = e.key === "ArrowLeft" ? -d : e.key === "ArrowRight" ? d : 0;
        const dy = e.key === "ArrowUp" ? -d : e.key === "ArrowDown" ? d : 0;
        setRect({ ...rect, x: Math.max(0, Math.min(window.innerWidth - rect.w, rect.x + dx)), y: Math.max(0, Math.min(window.innerHeight - rect.h, rect.y + dy)) });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // ---------- OCR card placement ----------
  useLayoutEffect(() => {
    if (phase !== "done" || !rect || !card.current) return;
    const h = card.current.offsetHeight;
    const W = window.innerWidth, H = window.innerHeight, gap = 16;
    let left = rect.x + rect.w + gap;
    if (left + CARD_W > W - gap) left = rect.x - gap - CARD_W;
    let top = rect.y;
    if (left < gap) { left = Math.min(Math.max(gap, rect.x), W - CARD_W - gap); top = rect.y + rect.h + gap; }
    top = Math.max(gap, Math.min(top, H - h - gap));
    setCardPos({ left, top });
  }, [phase, rect, result, tr, trErr]);
  const cardShown = useRef(false);
  useLayoutEffect(() => {
    if (phase !== "done") { cardShown.current = false; return; }
    if (cardShown.current || !card.current) return;
    cardShown.current = true;
    const fromLeft = rect && cardPos.left < rect.x;
    card.current.style.transformOrigin = fromLeft ? "100% 0" : "0 0";
    anim(card.current, [{ opacity: 0, transform: `translateX(${fromLeft ? 14 : -14}px) scale(.92)`, filter: "blur(10px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "bouncy" });
  });

  // ---------- mouse ----------
  const finishSelection = (r: Rect) => {
    if (mode === "ocr") recognise(r);
    else {
      setPhase("adjust");
      requestAnimationFrame(() => {
        const bar = root.current?.querySelector(".shot-bar");
        if (bar) anim(bar, [{ opacity: 0, transform: "translateY(-6px) scale(.96)", filter: "blur(4px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "bouncy" });
      });
    }
  };
  const onDown = (e: RMouseEvent) => {
    if (e.button === 2) {
      if (rect) { reset(); setPhase("idle"); } else close();
      return;
    }
    if (e.button !== 0 || phase === "busy") return;
    const handle = (e.target as HTMLElement).dataset.h as Handle | undefined;
    if (phase === "adjust" && rect && (handle || contains(rect, e.clientX, e.clientY))) {
      drag.current = { op: handle ?? "move", sx: e.clientX, sy: e.clientY, start: rect, moved: false, prev: null };
      return;
    }
    const prev = phase === "adjust" ? rect : null;
    if (phase === "done") reset();
    drag.current = { op: "new", sx: e.clientX, sy: e.clientY, start: { x: e.clientX, y: e.clientY, w: 0, h: 0 }, moved: false, prev };
    setPhase("drag");
  };
  const onMove = (e: RMouseEvent) => {
    setCursor({ x: e.clientX, y: e.clientY });
    const d = drag.current;
    if (!d) {
      if (phase === "idle") setHover(wins.find((w) => contains(w, e.clientX, e.clientY)) ?? null);
      return;
    }
    const dx = e.clientX - d.sx, dy = e.clientY - d.sy;
    if (Math.abs(dx) + Math.abs(dy) > 3) d.moved = true;
    if (!d.moved) return;
    const s = d.start, W = window.innerWidth, H = window.innerHeight;
    if (d.op === "new") {
      setHover(null);
      setRect({ x: Math.min(d.sx, e.clientX), y: Math.min(d.sy, e.clientY), w: Math.abs(dx), h: Math.abs(dy) });
    } else if (d.op === "move") {
      setRect({ ...s, x: Math.max(0, Math.min(W - s.w, s.x + dx)), y: Math.max(0, Math.min(H - s.h, s.y + dy)) });
    } else {
      let { x, y } = s;
      let x2 = s.x + s.w, y2 = s.y + s.h;
      if (d.op.includes("w")) x = Math.min(x2 - 8, Math.max(0, s.x + dx));
      if (d.op.includes("e")) x2 = Math.max(x + 8, Math.min(W, x2 + dx));
      if (d.op.includes("n")) y = Math.min(y2 - 8, Math.max(0, s.y + dy));
      if (d.op.includes("s")) y2 = Math.max(y + 8, Math.min(H, y2 + dy));
      setRect({ x, y, w: x2 - x, h: y2 - y });
    }
  };
  const onUp = () => {
    const d = drag.current;
    drag.current = null;
    if (!d) return;
    if (d.op !== "new") return; // move / resize finished, stay in adjust
    if (!d.moved && d.prev) {
      // A stray click outside an existing screenshot selection keeps it.
      setRect(d.prev);
      setPhase("adjust");
      return;
    }
    if (!d.moved) {
      // A click selects the window under the cursor (or the whole screen when there is none).
      const r = hover ?? { x: 0, y: 0, w: window.innerWidth, h: window.innerHeight };
      setRect(r);
      setHover(null);
      finishSelection(r);
      return;
    }
    if (!rect || rect.w < 6 || rect.h < 6) { setRect(null); setPhase("idle"); return; }
    finishSelection(rect);
  };

  // Toolbar under the selection (above it if there's no room, inside as a last resort).
  const barStyle = (() => {
    if (!rect) return {};
    const H = window.innerHeight, barH = 44, gap = 8;
    const top = rect.y + rect.h + gap + barH < H ? rect.y + rect.h + gap : rect.y - gap - barH > 0 ? rect.y - gap - barH : rect.y + rect.h - barH - gap;
    return { top, right: Math.max(8, window.innerWidth - (rect.x + rect.w)) };
  })();

  if (phase === "wait") return <div className="cap" />;
  const shown = rect ?? hover;
  return (
    <div className={`cap ${phase} ${mode}`} ref={root} onMouseDown={onDown} onMouseMove={onMove} onMouseUp={onUp} onContextMenu={(e) => e.preventDefault()}
      onDoubleClick={(e) => { if (phase === "adjust" && rect && contains(rect, e.clientX, e.clientY)) shotAction("copy"); }}>
      <img className="frame" src={src} alt="" draggable={false} />
      {!shown && <div className="dim" />}
      {phase === "idle" && !hover && (
        <>
          <div className="guide gx" style={{ top: cursor.y }} />
          <div className="guide gy" style={{ left: cursor.x }} />
        </>
      )}
      {phase === "idle" && (
        <div className="cap-hint">
          {mode === "shot" ? <Camera /> : <Languages />}
          {mode === "shot" ? "拖动框选，或单击选中窗口" : "拖动框选要识别的文字，或单击选中窗口"}
          <span className="kbd">Esc</span>退出
        </div>
      )}
      {shown && (
        <div className={`sel ${rect ? "" : "hovering"} ${phase === "busy" ? "scanning" : ""} ${phase === "adjust" ? "editable" : ""}`} ref={sel}
          style={{ left: shown.x, top: shown.y, width: shown.w, height: shown.h }}>
          {phase === "adjust" ? HANDLES.map((h) => <i key={h} className={`hd h-${h}`} data-h={h} />) : rect && [0, 1, 2, 3].map((i) => <i key={i} className="hd corner" />)}
          {phase === "busy" && <div className="beam" />}
        </div>
      )}
      {shown && phase !== "done" && (
        <div className="sel-size" style={{ left: shown.x, top: shown.y >= 24 ? shown.y - 22 : shown.y + shown.h + 6 }}>
          {Math.round(shown.w * ratio)} × {Math.round(shown.h * ratio)}
        </div>
      )}
      <div className="flash" />

      {phase === "adjust" && rect && (
        <div className="shot-bar glass" style={barStyle} onMouseDown={(e) => e.stopPropagation()} onMouseUp={(e) => e.stopPropagation()}>
          {note ? <span className="shot-note"><Check />{note}</span> : (
            <>
              <button className="btn ghost" onClick={() => shotAction("pin")} title="钉到屏幕"><Pin />钉图</button>
              <button className="btn ghost" onClick={() => recognise(rect)} title="识别并翻译文字"><ScanText />识别文字</button>
              <button className="btn ghost" onClick={() => shotAction("save")} title="保存为图片（Ctrl+S）"><Download />保存</button>
              <span className="bar-sep" />
              <button className="btn ghost icon" onClick={close} title="取消（Esc）"><X /></button>
              <button className="btn primary" onClick={() => shotAction("copy")} title="复制到剪贴板（Enter / 双击）"><Copy />复制</button>
            </>
          )}
        </div>
      )}

      {phase === "done" && (
        <div className="ocr glass" ref={card} style={{ left: cardPos.left, top: cardPos.top, width: CARD_W }} onMouseDown={(e) => e.stopPropagation()} onMouseUp={(e) => e.stopPropagation()}>
          <div className="ocr-head">
            <div className="ttl"><Languages />识别结果</div>
            <div>
              <button className="btn ghost icon" title="钉到屏幕" disabled={!result} onClick={async () => {
                if (!result || !rect) return;
                const o = (await api.captureOrigin()) ?? [0, 0];
                const [x, y, w, h] = phys(rect);
                await api.ocrPin(result.image, o[0] + x, o[1] + y, w, h);
                close();
              }}><Pin /></button>
              <button className="btn ghost icon" title="关闭（Esc）" onClick={close}><X /></button>
            </div>
          </div>
          {ocrErr ? (
            <div className="ocr-blk err"><TriangleAlert />{ocrErr}</div>
          ) : !result?.raw ? (
            <div className="ocr-blk err"><TriangleAlert />这片区域里没有识别到文字。可以框得更紧一些，或放大后再试。</div>
          ) : (
            <>
              <div className="ocr-blk">
                <div className="lang"><span>原文{result.lang ? ` · ${result.lang}` : ""}</span><span>{result.engine}</span></div>
                <Reveal key={`${result.id}-${merge}`} text={source} />
              </div>
              <div className="ocr-blk">
                <div className="lang"><span>译文{tr?.to ? ` · ${tr.to}` : ""}</span><span>{tr?.provider ?? ""}</span></div>
                {tr ? <Reveal key={tr.text} text={tr.text} step={10} />
                  : trErr ? <div className="tr-err"><TriangleAlert />{trErr}<button className="btn ghost" onClick={() => translate(source, result.id)}><RotateCw />重试</button></div>
                  : <><div className="sk" style={{ width: "40%" }} /><div className="sk" style={{ width: "92%" }} /><div className="sk" style={{ width: "66%" }} /></>}
              </div>
            </>
          )}
          <div className="ocr-foot">
            <Switch checked={merge} text="合并断行" onChange={(v) => { setMerge(v); if (result) translate(v ? result.merged : result.raw, result.id); }} disabled={!result?.raw} />
            <div className="grow" />
            <CopyButton label="原文" onCopy={() => api.copyText(source)} />
            <CopyButton primary label="复制译文" onCopy={() => api.copyText(tr?.text ?? "")} />
          </div>
        </div>
      )}
    </div>
  );
}
