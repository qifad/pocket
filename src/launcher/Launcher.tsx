import { listen } from "@tauri-apps/api/event";
import { Command, CornerDownLeft, Hourglass, Search, SearchX } from "lucide-react";
import { Fragment, KeyboardEvent, ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Clip, FileHit, Snippet, accelParts, api, errMsg, useSettings } from "../lib/api";
import { anim, placeIndicator, pop, useAnimatedHeight, useFlip, useMorphText } from "../lib/motion";
import { Item, MODES, groupsFor, limitsFor, parseQuery } from "./commands";

function highlight(text: string, q: string): ReactNode {
  const i = q ? text.toLowerCase().indexOf(q.toLowerCase()) : -1;
  if (i < 0) return text;
  return <>{text.slice(0, i)}<b>{text.slice(i, i + q.length)}</b>{text.slice(i + q.length)}</>;
}
const Keys = ({ keys }: { keys: string[] }) => <>{keys.map((k) => <span key={k} className="kbd">{k === "↵" ? <CornerDownLeft /> : k}</span>)}</>;

export function Launcher() {
  const [settings] = useSettings();
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const [note, setNote] = useState<string | null>(null);
  const [data, setData] = useState<{ clips: Clip[]; snips: Snippet[]; files: FileHit[]; for: string }>({ clips: [], snips: [], files: [], for: "" });
  const [reload, setReload] = useState(0);
  const [trRes, setTrRes] = useState<{ for: string; text?: string; provider?: string; to?: string; err?: string } | null>(null);
  const card = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const hl = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const pill = useRef<HTMLSpanElement>(null);
  const hints = useRef<HTMLDivElement>(null);
  const hiding = useRef(false);
  const shownAt = useRef(0);

  const [mode, query] = parseQuery(q);

  // Fetch clipboard / snippet matches; keep the previous results until the new ones arrive
  // so the list morphs instead of flashing empty.
  useEffect(() => {
    let alive = true;
    const lim = limitsFor(mode, query);
    Promise.all([
      lim.clips ? api.clipsList(query, "all", lim.clips) : Promise.resolve([]),
      lim.snips ? api.snippetsList(query).then((s) => s.slice(0, lim.snips)) : Promise.resolve([]),
      lim.files ? api.filesSearch(query, lim.files) : Promise.resolve([]),
    ]).then(([clips, snips, files]) => alive && setData({ clips, snips, files, for: q })).catch(() => {});
    return () => { alive = false; };
  }, [mode, query, reload]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const un = listen("clips-changed", () => setReload((r) => r + 1));
    return () => { un.then((f) => f()); };
  }, []);

  // "t " mode: translate what's typed, after a short pause.
  useEffect(() => {
    if (mode !== "tr" || !query) { setTrRes(null); return; }
    let alive = true;
    const t = setTimeout(() => {
      api.translate(query)
        .then((r) => alive && setTrRes({ for: query, text: r.text, provider: r.provider, to: r.to }))
        .catch((e) => alive && setTrRes({ for: query, err: errMsg(e) }));
    }, 450);
    return () => { alive = false; clearTimeout(t); };
  }, [mode, query]);
  const trReady = trRes && trRes.for === query ? trRes : null;

  const groups = useMemo(() => groupsFor(mode, query, data.clips, data.snips, data.files), [mode, query, data]);
  const rows = groups.flatMap((g) => g.items);
  const cur = Math.min(sel, Math.max(0, rows.length - 1));
  const listKey = groups.map((g) => g.items.map((i) => i.key).join()).join("|") + (note ?? "") + mode + (mode === "tr" ? `${query}|${trReady?.text ?? trReady?.err ?? ""}` : "");

  useFlip(list, [listKey]);
  useAnimatedHeight(body, [listKey]);
  useMorphText(pill, MODES[mode].label, { width: true });
  useLayoutEffect(() => {
    if (!hl.current) return;
    const row = list.current?.querySelectorAll<HTMLElement>(".row")[cur];
    placeIndicator(hl.current, row);
    row?.scrollIntoView({ block: "nearest" });
  }, [cur, listKey]);
  const firstMode = useRef(true);
  useLayoutEffect(() => {
    if (firstMode.current) { firstMode.current = false; return; }
    pop(pill.current, 0.9);
    hints.current?.querySelectorAll(":scope > span").forEach((s, i) => anim(s, [{ opacity: 0, transform: "translateY(5px)", filter: "blur(3px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "smooth", delay: i * 40 }));
  }, [mode]);

  const playOpen = () => {
    const el = card.current!;
    el.getAnimations().forEach((a) => a.cancel());
    el.classList.remove("away");
    anim(el, [{ opacity: 0, transform: "translateY(-12px) scale(.94)", filter: "blur(12px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { dur: 520 });
    el.classList.remove("sweeping"); void el.offsetWidth; el.classList.add("sweeping");
  };
  /** Reset to a clean, invisible state so the next show never flashes old results. */
  const resetAway = () => {
    hiding.current = false;
    setQ(""); setSel(0); setNote(null);
    card.current?.classList.add("away");
  };
  const close = () => {
    if (hiding.current) return;
    hiding.current = true;
    anim(card.current!, [{ opacity: 1, transform: "none", filter: "blur(0)" }, { opacity: 0, transform: "translateY(-6px) scale(.96)", filter: "blur(8px)" }], { ease: "in", dur: 160, fill: "forwards" })
      .finished.then(() => { resetAway(); return api.hideLauncher(); });
  };

  useEffect(() => {
    const un = listen<string>("launcher-shown", (e) => {
      shownAt.current = performance.now();
      hiding.current = false;
      setQuery(e.payload ?? "");
      setReload((r) => r + 1);
      playOpen();
    });
    // Another mode's shortcut pressed while open: switch in place.
    const un2 = listen<string>("launcher-mode", (e) => setQuery(e.payload ?? ""));
    // Showing the window can fire a stray blur first; ignoring it keeps the mode prefix the
    // shortcut asked for. Real blurs (user clicked elsewhere) come later.
    const onBlur = () => { if (performance.now() - shownAt.current > 400) resetAway(); };
    window.addEventListener("blur", onBlur);
    return () => { un.then((f) => f()); un2.then((f) => f()); window.removeEventListener("blur", onBlur); };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  /** Replace the query (e.g. a mode prefix) and put the caret at the end. */
  const setQuery = (v: string) => {
    setQ(v); setSel(0); setNote(null);
    requestAnimationFrame(() => { const i = input.current; if (i) { i.focus(); i.setSelectionRange(v.length, v.length); } });
  };

  const run = async (it: Item | undefined, copyOnly: boolean, el?: Element | null) => {
    if (!it) return;
    if (el) anim(el, [{ transform: "scale(1)" }, { transform: "scale(.97)", offset: 0.3 }, { transform: "scale(1)" }], { ease: "out", dur: 320 });
    if (hl.current) anim(hl.current, [{ filter: "brightness(1)" }, { filter: "brightness(1.35) saturate(1.3)", offset: 0.3 }, { filter: "brightness(1)" }], { ease: "out", dur: 420 });
    try {
      const r = await it.run({ settings, copyOnly: copyOnly && it.kind !== "cmd", setQuery });
      if (r === "hide") close();
    } catch (e) {
      setNote(errMsg(e));
    }
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (rows.length) setSel((cur + (e.key === "ArrowDown" ? 1 : -1) + rows.length) % rows.length);
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (mode === "tr") {
        if (!trReady?.text) return;
        if (e.ctrlKey) api.pasteText(trReady.text).catch((err) => setNote(errMsg(err)));
        else api.copyText(trReady.text).then(close);
        return;
      }
      run(rows[cur], e.ctrlKey, list.current?.querySelectorAll(".row")[cur]);
    } else if (e.key === "Escape") {
      e.preventDefault();
      if (q) setQ(""); else close();
    }
  };

  const soon = MODES[mode].soon;
  const loading = data.for !== q && !rows.length;
  let n = -1;
  return (
    <div className="stage" onMouseDown={(e) => { if (e.target === e.currentTarget) close(); }}>
      <div className="launcher away" ref={card}>
        <div className="l-input">
          <span className="s-ic"><Search /></span>
          <input ref={input} value={q} placeholder="搜索文件、剪贴板、片段和命令…  f 文件 · c 剪贴板 · ; 片段" autoComplete="off" spellCheck={false}
            onChange={(e) => { setQ(e.target.value); setSel(0); setNote(null); }} onKeyDown={onKey} />
          <span className="mode-pill" ref={pill}>{MODES[mode].label}</span>
        </div>
        <div className="l-body" ref={body}>
          <div className="l-scroll scroll" ref={scroller}
            onMouseMove={(e) => hl.current?.style.setProperty("--mx", `${e.clientX - hl.current.getBoundingClientRect().left}px`)}>
            <div className="hl" ref={hl} />
            <div className="lst" ref={list}>
              {note && <div className="l-note" data-key="note">{note}</div>}
              {mode === "tr" ? (
                <div className="tr" data-key="tr">
                  <div className="tr-src"><span className="lbl">原文</span>{query || <span className="muted">输入要翻译的文字，中文会翻成英文，其他语言翻成中文</span>}</div>
                  <div className="tr-dst">
                    <span className="lbl">译文{trReady?.provider ? ` · ${trReady.provider}` : ""}</span>
                    <div className="tr-out">
                      {!query ? <span className="muted">—</span>
                        : trReady?.err ? <span className="tr-err">{trReady.err}</span>
                        : trReady?.text ? <span className="tr-text">{trReady.text}</span>
                        : <><div className="sk" style={{ width: "78%" }} /><div className="sk" style={{ width: "44%" }} /></>}
                    </div>
                  </div>
                </div>
              ) : soon ? (
                <div className="l-empty" data-key={`soon-${mode}`}><Hourglass /><div>{soon}</div><span>现在可以输入 &gt; 查看命令</span></div>
              ) : !rows.length && !loading ? (
                <div className="l-empty" data-key="empty"><SearchX /><div>{query ? `没有找到「${query}」` : mode === "clip" ? "剪贴板里还没有记录" : mode === "file" ? "输入文件名开始搜索，支持拼音首字母和 ext:png" : "这里还是空的"}</div><span>试试 &gt; 查看全部命令</span></div>
              ) : groups.map((g) => (
                <Fragment key={g.title}>
                  <div className="gt" data-key={`g-${g.title}`}><span>{g.title}</span><span>{g.items.length}</span></div>
                  {g.items.map((it) => {
                    n++;
                    const i = n;
                    return (
                      <div key={it.key} data-key={it.key} className={`row ${i === cur ? "active" : ""}`}
                        onMouseMove={() => i !== cur && setSel(i)} onClick={(e) => run(it, e.ctrlKey, e.currentTarget)}>
                        <span className={`ic ${it.thumb ? "has-thumb" : ""}`}>{it.thumb ? <img src={it.thumb} alt="" draggable={false} /> : <it.icon />}</span>
                        <span className={`nm ${it.mono ? "mono" : ""}`}>{highlight(it.name, query)}</span>
                        <span className="pt">{it.desc}</span>
                        {(() => {
                          const keys = it.action ? accelParts(settings?.shortcuts[it.action] ?? "") : it.keys;
                          return keys?.length ? <span className="mt"><Keys keys={keys} /></span> : null;
                        })()}
                        <span className="kbd enter"><CornerDownLeft /></span>
                      </div>
                    );
                  })}
                </Fragment>
              ))}
            </div>
          </div>
        </div>
        <div className="l-foot">
          <div className="brand"><span className="logo sm"><Command /></span>Pocket</div>
          <div className="hints" ref={hints} key={mode}>
            {MODES[mode].hints.map(([t, k]) => <span key={t}>{t} <Keys keys={k} /></span>)}
          </div>
        </div>
      </div>
    </div>
  );
}
