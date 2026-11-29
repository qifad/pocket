import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

export type Theme = "auto" | "light" | "dark";
export interface Settings {
  theme: Theme;
  /** action -> accelerator ("" = off). Actions: launcher, clipboard, snippets, files, main. */
  shortcuts: Record<string, string>;
  autostart: boolean;
  closeToTray: boolean;
  clipboardPaused: boolean;
  clipboardMaxItems: number;
  clipboardMaxDays: number;
  clipboardIgnoreApps: string[];
  ocrEngine: "windows" | "paddle";
  screenshotDir: string;
  updateCheck: boolean;
  widgetOnTop: boolean;
  widgetOpacity: number;
  focusMinutes: number;
  breakMinutes: number;
  longBreakMinutes: number;
  longBreakEvery: number;
  focusAutoBreak: boolean;
  searchRoots: string[];
  searchExcludes: string[];
}
export interface OcrLine { text: string; x: number; y: number; w: number; h: number }
export interface OcrResult { id: number; lines: OcrLine[]; raw: string; merged: string; lang: string; image: string; engine: string }
export interface ModelStatus { state: "missing" | "downloading" | "ready"; received: number; total: number; error: string | null }
export interface Shot { id: number; path: string; width: number; height: number; savedPath: string | null; createdAt: number }
export interface UpdateInfo { version: string; current: string; notes: string; date: string | null }
export interface UpdateProgress { phase: "download" | "backup" | "install"; done: number; total: number | null }
export interface WinRect { x: number; y: number; w: number; h: number }
export interface Translation { text: string; from: string; to: string; provider: string }
export interface OcrHistoryItem {
  id: number; image: string | null; width: number; height: number; text: string;
  translation: string | null; fromLang: string | null; toLang: string | null; createdAt: number;
}
export interface FileHit { path: string; name: string; isDir: boolean; size: number; modified: number; opened: number }
export interface IndexStatus { state: "loading" | "scanning" | "ready" | "empty"; count: number; scanned: number; roots: string[]; builtAt: number; changes: number }
export interface AppInfo { version: string; dataDir: string; shortcutErrors: Record<string, string>; shortcutActions: [string, string][] }

export type ClipKind = "text" | "image" | "files";
export type ClipFilter = "all" | "text" | "image" | "files" | "pinned";
export interface Clip {
  id: number;
  kind: ClipKind;
  text: string | null;
  hash: string;
  image: string | null;
  thumb: string | null;
  width: number | null;
  height: number | null;
  size: number;
  source: string | null;
  pinned: boolean;
  copyCount: number;
  createdAt: number;
}
export interface FileInfo { path: string; name: string; exists: boolean; isDir: boolean; size: number }
export interface Snippet { id: number | null; keyword: string; name: string; body: string; useCount: number; updatedAt: number }
export interface Expanded { text: string; cursorBack: number }

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  updateSettings: (patch: Partial<Settings>) => invoke<Settings>("update_settings", { patch }),
  pauseShortcut: (paused: boolean) => invoke<void>("pause_shortcut", { paused }),
  showMain: (page?: string) => invoke<void>("show_main", { page: page ?? null }),
  hideLauncher: () => invoke<void>("hide_launcher"),
  frontendReady: () => invoke<void>("frontend_ready"),
  openDataDir: () => invoke<void>("open_data_dir"),
  quit: () => invoke<void>("quit_app"),

  clipsList: (query: string, filter: ClipFilter, limit = 200, offset = 0) => invoke<Clip[]>("clips_list", { query, filter, limit, offset }),
  clipsCount: () => invoke<number>("clips_count"),
  /** Copy back to the clipboard; with `paste`, also paste into the previous window. */
  clipUse: (id: number, paste: boolean) => invoke<void>("clip_use", { id, paste }),
  clipSetPinned: (id: number, pinned: boolean) => invoke<void>("clip_set_pinned", { id, pinned }),
  clipDelete: (id: number) => invoke<Clip | null>("clip_delete", { id }),
  clipRestore: (clip: Clip) => invoke<void>("clip_restore", { clip }),
  clipsClear: (keepPinned: boolean) => invoke<number>("clips_clear", { keepPinned }),
  fileInfos: (paths: string[]) => invoke<FileInfo[]>("file_infos", { paths }),

  snippetsList: (query = "") => invoke<Snippet[]>("snippets_list", { query }),
  snippetSave: (snippet: Snippet) => invoke<Snippet>("snippet_save", { snippet }),
  snippetDelete: (id: number) => invoke<void>("snippet_delete", { id }),
  snippetPreview: (body: string) => invoke<Expanded>("snippet_preview", { body }),
  snippetUse: (id: number, paste: boolean) => invoke<void>("snippet_use", { id, paste }),

  filesSearch: (query: string, limit = 30) => invoke<FileHit[]>("files_search", { query, limit }),
  indexStatus: () => invoke<IndexStatus>("index_status"),
  indexRebuild: () => invoke<void>("index_rebuild"),
  fixedDrives: () => invoke<string[]>("fixed_drives"),
  fileOpen: (path: string) => invoke<void>("file_open", { path }),
  fileReveal: (path: string) => invoke<void>("file_reveal", { path }),
  fileCopyPath: (path: string) => invoke<void>("file_copy_path", { path }),

  /** "ocr": select → recognise; "shot": select → copy / save / pin. */
  ocrStart: (mode: "ocr" | "shot" = "ocr") => invoke<void>("ocr_start", { mode }),
  captureShow: () => invoke<void>("capture_show"),
  captureClose: () => invoke<void>("capture_close"),
  captureOrigin: () => invoke<[number, number] | null>("capture_origin"),
  /** Rectangle in physical pixels of the frozen frame. */
  ocrRecognize: (x: number, y: number, w: number, h: number) => invoke<OcrResult>("ocr_recognize", { x, y, w, h }),
  translate: (text: string, historyId?: number) => invoke<Translation>("translate_text", { text, historyId: historyId ?? null }),
  ocrHistory: (query = "", limit = 200) => invoke<OcrHistoryItem[]>("ocr_history_list", { query, limit }),
  ocrHistoryDelete: (id: number) => invoke<void>("ocr_history_delete", { id }),
  /** Physical screen rectangle. */
  ocrPin: (image: string, x: number, y: number, w: number, h: number) => invoke<void>("ocr_pin", { image, x, y, w, h }),
  pinSrc: () => invoke<string | null>("pin_src"),
  ocrLanguages: () => invoke<string[]>("ocr_languages"),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  pasteText: (text: string) => invoke<void>("paste_text", { text }),

  ocrModelStatus: () => invoke<ModelStatus>("ocr_model_status"),
  ocrModelDownload: () => invoke<void>("ocr_model_download"),
  ocrModelCancel: () => invoke<void>("ocr_model_cancel"),
  ocrModelRemove: () => invoke<void>("ocr_model_remove"),

  /** Physical rect within the frozen frame. action: "copy" | "save" | "none". */
  shotFinish: (x: number, y: number, w: number, h: number, action: "copy" | "save" | "none") => invoke<Shot>("shot_finish", { x, y, w, h, action }),
  shotsList: (limit = 200) => invoke<Shot[]>("shots_list", { limit }),
  shotDelete: (id: number) => invoke<void>("shot_delete", { id }),
  shotCopy: (id: number) => invoke<void>("shot_copy", { id }),
  shotSave: (id: number) => invoke<string>("shot_save", { id }),
  shotPin: (id: number) => invoke<void>("shot_pin", { id }),
  shotDir: () => invoke<string>("shot_dir"),
  shotOpenDir: () => invoke<void>("shot_open_dir"),
  openFile: (path: string) => invoke<void>("open_file", { path }),

  updateCheck: () => invoke<UpdateInfo | null>("update_check"),
  updatePending: () => invoke<UpdateInfo | null>("update_pending"),
  updateInstall: () => invoke<void>("update_install"),
  backupsDir: () => invoke<string>("backups_dir"),
};

/** Newest version found by the background check (or a manual one), kept live by events. */
export function useUpdate() {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  useEffect(() => {
    api.updatePending().then((i) => i && setInfo(i));
    const a = listen<UpdateInfo>("update-available", (e) => setInfo(e.payload));
    const b = listen<UpdateProgress>("update-progress", (e) => setProgress(e.payload));
    return () => { a.then((f) => f()); b.then((f) => f()); };
  }, []);
  return { info, setInfo, progress, setProgress };
}

/** PaddleOCR model status, kept live by `ocr-model` events. */
export function useModelStatus(): ModelStatus | null {
  const [s, setS] = useState<ModelStatus | null>(null);
  useEffect(() => {
    api.ocrModelStatus().then(setS);
    const un = listen<ModelStatus>("ocr-model", (e) => setS(e.payload));
    return () => { un.then((f) => f()); };
  }, []);
  return s;
}

/** Index status, kept live by the backend's `index-status` events. */
export function useIndexStatus(): IndexStatus | null {
  const [s, setS] = useState<IndexStatus | null>(null);
  useEffect(() => {
    api.indexStatus().then(setS);
    const un = listen<IndexStatus>("index-status", (e) => setS(e.payload));
    return () => { un.then((f) => f()); };
  }, []);
  return s;
}

/** Re-run `load` now and whenever one of `events` fires (from any window). */
export function useLive<T>(load: () => Promise<T>, deps: unknown[], events: string[]): [T | null, () => void] {
  const [data, setData] = useState<T | null>(null);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let alive = true;
    load().then((d) => alive && setData(d)).catch(() => {});
    return () => { alive = false; };
  }, [...deps, tick]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const uns = events.map((e) => listen(e, () => setTick((t) => t + 1)));
    return () => { uns.forEach((u) => u.then((f) => f())); };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  return [data, () => setTick((t) => t + 1)];
}

/** Turn any thrown invoke error into a readable message. */
export const errMsg = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e));

export function applyTheme(t: Theme) {
  if (t === "auto") document.documentElement.removeAttribute("data-theme");
  else document.documentElement.setAttribute("data-theme", t);
}

/** Settings shared across windows: every window re-renders on `settings-changed`. */
export function useSettings() {
  const [settings, setSettings] = useState<Settings | null>(null);
  useEffect(() => {
    let alive = true;
    api.getSettings().then((s) => alive && setSettings(s));
    const un = listen<Settings>("settings-changed", (e) => setSettings(e.payload));
    return () => { alive = false; un.then((f) => f()); };
  }, []);
  useEffect(() => { if (settings) applyTheme(settings.theme); }, [settings?.theme]);
  const update = async (patch: Partial<Settings>) => {
    const next = await api.updateSettings(patch);
    setSettings(next);
    return next;
  };
  return [settings, update] as const;
}

const KEY_NAMES: Record<string, string> = {
  Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/", Backslash: "\\", Backquote: "`", Minus: "-", Equal: "=",
  BracketLeft: "[", BracketRight: "]", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→", Control: "Ctrl", Super: "Win",
};
/** "Alt+Space" -> ["Alt", "Space"], "Ctrl+Shift+KeyK" -> ["Ctrl", "Shift", "K"], "Ctrl+Shift+Semicolon" -> [..., ";"] */
export function accelParts(accel: string): string[] {
  if (!accel) return [];
  return accel.split("+").map((p) => KEY_NAMES[p] ?? p.replace(/^Key([A-Z])$/, "$1").replace(/^Digit(\d)$/, "$1").replace(/^Numpad(\d)$/, "Num$1"));
}
export const accelText = (accel: string) => accelParts(accel).join(" + ");
