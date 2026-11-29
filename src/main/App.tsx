import { listen } from "@tauri-apps/api/event";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ToastProvider, useToast } from "../components/Toast";
import { api, useLive, useSettings } from "../lib/api";
import { anim } from "../lib/motion";
import { ClipboardPage } from "./ClipboardPage";
import { FileSearchPage } from "./FileSearchPage";
import { NotesPage } from "./NotesPage";
import { OcrPage } from "./OcrPage";
import { ShotsPage } from "./ShotsPage";
import { ALL_PAGES, pageById } from "./pages";
import { Placeholder } from "./Placeholder";
import { SettingsPage } from "./SettingsPage";
import { SnippetsPage } from "./SnippetsPage";
import { Sidebar } from "./Sidebar";
import { Titlebar } from "./Titlebar";

export function App() {
  const [settings, update] = useSettings();
  const [page, setPage] = useState("clipboard");
  const dir = useRef(1);
  const host = useRef<HTMLDivElement>(null);
  const pageRef = useRef(page);
  pageRef.current = page;

  /** Leave a snapshot of the old page that blurs away while the new one slides in. */
  const go = (id: string) => {
    const cur = pageRef.current;
    if (id === cur) return;
    const order = ALL_PAGES.map((p) => p.id);
    dir.current = Math.sign(order.indexOf(id) - order.indexOf(cur)) || 1;
    const old = host.current?.querySelector<HTMLElement>(".pg:not(.ghost)");
    if (old && host.current) {
      const ghost = old.cloneNode(true) as HTMLElement;
      ghost.classList.add("ghost");
      ghost.setAttribute("aria-hidden", "true");
      host.current.appendChild(ghost);
      anim(ghost, [{ opacity: 1, transform: "none", filter: "blur(0)" }, { opacity: 0, transform: `translateY(${-10 * dir.current}px)`, filter: "blur(5px)" }], { ease: "in", dur: 150, fill: "forwards" })
        .finished.finally(() => ghost.remove());
    }
    setPage(id);
  };

  // Ctrl+1…8 jumps to the n-th page (same order as the sidebar).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.shiftKey || !/^Digit[1-9]$/.test(e.code)) return;
      const p = ALL_PAGES[Number(e.code.slice(5)) - 1];
      if (p) { e.preventDefault(); go(p.id); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Tray menu "设置" and similar ask the window to navigate.
  useEffect(() => {
    const un = listen<string>("navigate", (e) => go(e.payload));
    return () => { un.then((f) => f()); };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Show the window only once the theme is applied, so it never flashes white.
  useEffect(() => {
    if (settings) requestAnimationFrame(() => requestAnimationFrame(() => api.frontendReady()));
  }, [settings === null]); // eslint-disable-line react-hooks/exhaustive-deps

  const firstPage = useRef(true);
  useLayoutEffect(() => {
    if (firstPage.current) { firstPage.current = false; return; }
    const el = host.current?.querySelector(".pg:not(.ghost)");
    if (el) anim(el, [{ opacity: 0, transform: `translateY(${14 * dir.current}px)`, filter: "blur(5px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "smooth", delay: 60 });
  }, [page]);

  // Tell the user once per version when the background check finds an update.
  const toastRef = useRef<((m: string) => void) | null>(null);
  useEffect(() => {
    const un = listen<{ version: string }>("update-available", (e) => {
      const key = `pocket.update-notified.${e.payload.version}`;
      try { if (localStorage.getItem(key)) return; localStorage.setItem(key, "1"); } catch { /* ignore */ }
      toastRef.current?.(`发现新版本 ${e.payload.version}，可在「设置 → 关于与更新」中安装`);
    });
    return () => { un.then((f) => f()); };
  }, []);

  const [clipCount] = useLive(api.clipsCount, [], ["clips-changed"]);
  const [snippetDraft, setSnippetDraft] = useState<string | null>(null);

  const def = pageById(page);
  const body = () => {
    if (!settings) return null;
    switch (page) {
      case "settings": return <SettingsPage settings={settings} update={update} />;
      case "clipboard": return <ClipboardPage settings={settings} update={update} onSaveSnippet={(t) => { setSnippetDraft(t); go("snippets"); }} />;
      case "search": return <FileSearchPage />;
      case "ocr": return <OcrPage settings={settings} />;
      case "shots": return <ShotsPage settings={settings} />;
      case "notes": return <NotesPage settings={settings} update={update} />;
      case "snippets": return <SnippetsPage draft={snippetDraft} onDraftUsed={() => setSnippetDraft(null)} />;
      default: return <Placeholder page={def} />;
    }
  };
  return (
    <ToastProvider>
      <ToastBridge onReady={(t) => { toastRef.current = t; }} />
      <div className="app">
        <Sidebar page={page} onGo={go} counts={{ clipboard: clipCount }} />
        <div className="content">
          <Titlebar title={def.label} dir={dir.current} />
          <div className="host" ref={host}>
            <div className="pg" key={page}>{body()}</div>
          </div>
        </div>
      </div>
    </ToastProvider>
  );
}

/** Hands the toast function (only reachable inside the provider) to App. */
function ToastBridge({ onReady }: { onReady: (t: (m: string) => void) => void }) {
  const toast = useToast();
  useEffect(() => { onReady((m) => toast(m)); }, [toast]); // eslint-disable-line react-hooks/exhaustive-deps
  return null;
}
