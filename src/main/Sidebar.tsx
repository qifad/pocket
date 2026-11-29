import { Command } from "lucide-react";
import { useEffect, useLayoutEffect, useRef } from "react";
import { Roll } from "../components/Roll";
import { placeIndicator, pop } from "../lib/motion";
import { ALL_PAGES, PAGES, PageDef, SETTINGS_PAGE } from "./pages";

export function Sidebar({ page, onGo, counts = {} }: { page: string; onGo: (id: string) => void; counts?: Record<string, number | null> }) {
  const nav = useRef<HTMLElement>(null);
  const ind = useRef<HTMLSpanElement>(null);
  const first = useRef(true);
  const place = (instant: boolean) => {
    const a = nav.current?.querySelector<HTMLElement>(`[data-p="${page}"]`);
    if (ind.current) placeIndicator(ind.current, a, instant);
  };
  useLayoutEffect(() => { place(first.current); first.current = false; }, [page]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { document.fonts?.ready.then(() => place(true)); }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const link = (p: PageDef) => (
    <a key={p.id} data-p={p.id} className={p.id === page ? "on" : ""} role="tab" aria-selected={p.id === page} tabIndex={0}
      onClick={(e) => { pop(e.currentTarget.querySelector("svg"), p.id === page ? 0.8 : 0.7); onGo(p.id); }}
      onKeyDown={(e) => e.key === "Enter" && onGo(p.id)}>
      <p.icon />{p.label}
      {counts[p.id] != null && counts[p.id]! > 0 && <Roll className="count" value={String(counts[p.id])} />}
      <span className="hint-k">Ctrl {ALL_PAGES.indexOf(p) + 1}</span>
    </a>
  );
  return (
    <aside className="side">
      <div className="brand" data-tauri-drag-region><span className="logo md"><Command /></span>Pocket</div>
      <nav className="nav" ref={nav} role="tablist">
        <span className="ind" ref={ind} />
        {PAGES.map(link)}
        <span className="spacer" />
        {link(SETTINGS_PAGE)}
      </nav>
    </aside>
  );
}
