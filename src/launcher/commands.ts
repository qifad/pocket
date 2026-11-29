import { AppWindow, Camera, Clipboard, FolderSearch, ListPlus, LucideIcon, Power, ScanText, Settings, StickyNote, SunMoon, TextQuote, Timer } from "lucide-react";
import { desk, parseDue } from "../lib/desk";
import { Clip, FileHit, Settings as S, Snippet, api } from "../lib/api";
import { fileIcon, parentDir } from "../lib/files";
import { LOOK_ICON, assetUrl, clipTitle, lookOf, relTime, sourceName } from "../lib/clip";

/** "gone": the backend already moved focus away (paste); "hide": play the close animation. */
export type RunResult = "hide" | "stay" | "gone";
export interface RunCtx { settings: S | null; copyOnly: boolean; setQuery: (q: string) => void }

export interface Item {
  key: string;
  kind: "cmd" | "clip" | "snip" | "file";
  name: string;
  desc: string;
  icon: LucideIcon;
  thumb?: string;
  mono?: boolean;
  /** Extra search terms for commands: English words and pinyin initials. */
  kw?: string;
  keys?: string[];
  /** Global-shortcut action whose current keys are shown on the row. */
  action?: string;
  run: (ctx: RunCtx) => Promise<RunResult>;
}

const hide = async (p: Promise<unknown>) => { await p; return "hide" as const; };

export const COMMANDS: Item[] = [
  { key: "clipboard", kind: "cmd", action: "clipboard", name: "剪贴板历史", desc: "搜索并粘贴复制过的内容", icon: Clipboard, kw: "clipboard history jqb jianqieban", run: async ({ setQuery }) => { setQuery("c "); return "stay"; } },
  { key: "snippets", kind: "cmd", action: "snippets", name: "文本片段", desc: "插入常用文本", icon: TextQuote, kw: "snippets wbpd pianduan", run: async ({ setQuery }) => { setQuery(";"); return "stay"; } },
  { key: "files", kind: "cmd", action: "files", name: "搜索文件", desc: "按文件名搜索整台电脑", icon: FolderSearch, kw: "files search sswj wenjian", run: async ({ setQuery }) => { setQuery("f "); return "stay"; } },
  { key: "shot", kind: "cmd", action: "shot", name: "截图", desc: "框选或单击窗口，复制、保存或钉图", icon: Camera, kw: "screenshot capture snip jt jietu", run: async () => { await api.ocrStart("shot"); return "gone"; } },
  { key: "ocr", kind: "cmd", action: "ocr", name: "截图翻译", desc: "框选屏幕文字，识别并翻译", icon: ScanText, kw: "ocr screenshot translate jtfy fanyi", run: async () => { await api.ocrStart(); return "gone"; } },
  { key: "widget", kind: "cmd", action: "widget", name: "悬浮便签", desc: "显示或隐藏桌面上的便签、待办和专注计时", icon: StickyNote, kw: "notes todo widget sticky bq bianqian daiban", run: () => hide(desk.widgetToggle()) },
  { key: "focus", kind: "cmd", name: "开始 / 暂停专注", desc: "番茄钟：专注结束会提醒你休息", icon: Timer, kw: "focus pomodoro timer zz zhuanzhu fanqie", run: () => hide(desk.focusControl("toggle")) },
  { key: "main", kind: "cmd", action: "main", name: "打开主窗口", desc: "管理剪贴板、片段和设置", icon: AppWindow, kw: "main window dkzck zhuchuangkou", run: () => hide(api.showMain()) },
  { key: "settings", kind: "cmd", name: "打开设置", desc: "快捷键、主题、剪贴板", icon: Settings, kw: "settings preferences dksz shezhi", run: () => hide(api.showMain("settings")) },
  {
    key: "theme", kind: "cmd", name: "切换深浅色", desc: "在浅色和深色之间切换", icon: SunMoon, kw: "theme dark light toggle qhsqs zhuti",
    run: async ({ settings: s }) => {
      const dark = s?.theme === "dark" || (s?.theme !== "light" && matchMedia("(prefers-color-scheme: dark)").matches);
      await api.updateSettings({ theme: dark ? "light" : "dark" });
      return "stay";
    },
  },
  { key: "quit", kind: "cmd", name: "退出 Pocket", desc: "关闭后台进程，快捷键也会失效", icon: Power, kw: "quit exit tc tuichu", run: () => hide(api.quit()) },
];

export function clipItem(c: Clip): Item {
  const look = lookOf(c);
  return {
    key: `clip-${c.id}`, kind: "clip", name: clipTitle(c), desc: `${sourceName(c.source)} · ${relTime(c.createdAt)}`,
    icon: LOOK_ICON[look], thumb: c.kind === "image" ? assetUrl(c.thumb) : undefined, mono: look === "code",
    run: async ({ copyOnly }) => {
      if (copyOnly) return hide(api.clipUse(c.id, false));
      await api.clipUse(c.id, true);
      return "gone";
    },
  };
}

export function fileItem(f: FileHit): Item {
  return {
    key: `file-${f.path}`, kind: "file", name: f.name, desc: parentDir(f.path), icon: fileIcon(f.name, f.isDir),
    // Enter opens; Ctrl+Enter shows it in Explorer.
    run: async ({ copyOnly }) => hide(copyOnly ? api.fileReveal(f.path) : api.fileOpen(f.path)),
  };
}

export function snipItem(s: Snippet): Item {
  return {
    key: `snip-${s.id}`, kind: "snip", name: `;${s.keyword}`, desc: `${s.name} · ${s.body.replace(/\s+/g, " ").slice(0, 60)}`, icon: TextQuote, mono: true,
    run: async ({ copyOnly }) => {
      if (copyOnly) return hide(api.snippetUse(s.id!, false));
      await api.snippetUse(s.id!, true);
      return "gone";
    },
  };
}

/** "+ 交报告 周五 18:00" adds a todo straight from the launcher. */
export function todoItem(q: string): Item {
  const { text, dueAt } = parseDue(q);
  const when = dueAt ? ` · 截止 ${new Date(dueAt).toLocaleString("zh-CN", { month: "numeric", day: "numeric", weekday: "short", hour: "2-digit", minute: "2-digit" })}` : "";
  return {
    key: "todo-add", kind: "cmd", name: text ? `添加待办：${text}` : "输入要做的事", desc: text ? `回车添加${when}` : "结尾可以写「明天」「周五 18:00」", icon: ListPlus,
    run: async () => {
      if (!text) return "stay";
      const timed = dueAt != null && !(new Date(dueAt).getHours() === 23 && new Date(dueAt).getMinutes() === 59);
      return hide(desk.todoAdd(text, dueAt, timed));
    },
  };
}

export type Mode = "all" | "file" | "clip" | "snip" | "tr" | "cmd" | "todo";
const PASTE_HINTS: [string, string[]][] = [["粘贴", ["↵"]], ["仅复制", ["Ctrl", "↵"]]];
export const MODES: Record<Mode, { label: string; hints: [string, string[]][]; soon?: string }> = {
  all: { label: "全部", hints: [["打开", ["↵"]], ["所在位置 / 仅复制", ["Ctrl", "↵"]]] },
  file: { label: "文件", hints: [["打开", ["↵"]], ["所在位置", ["Ctrl", "↵"]]] },
  clip: { label: "剪贴板", hints: PASTE_HINTS },
  snip: { label: "文本片段", hints: [["插入", ["↵"]], ["仅复制", ["Ctrl", "↵"]]] },
  tr: { label: "翻译", hints: [["复制译文", ["↵"]], ["粘贴到原窗口", ["Ctrl", "↵"]]] },
  cmd: { label: "命令", hints: [["运行", ["↵"]], ["关闭", ["Esc"]]] },
  todo: { label: "待办", hints: [["添加待办", ["↵"]], ["关闭", ["Esc"]]] },
};

export function parseQuery(q: string): [Mode, string] {
  if (q.startsWith("f ")) return ["file", q.slice(2).trim()];
  if (q.startsWith("c ")) return ["clip", q.slice(2).trim()];
  if (q.startsWith(";")) return ["snip", q.slice(1).trim()];
  if (q.startsWith("t ")) return ["tr", q.slice(2).trim()];
  if (q.startsWith(">")) return ["cmd", q.slice(1).trim()];
  if (q.startsWith("+")) return ["todo", q.slice(1).trim()];
  return ["all", q.trim()];
}

export function matchesCmd(it: Item, q: string) {
  if (!q) return true;
  const hay = `${it.name} ${it.desc} ${it.kw ?? ""}`.toLowerCase();
  return q.toLowerCase().split(/\s+/).every((w) => hay.includes(w));
}

/** How many of each source to fetch for a mode. */
export function limitsFor(mode: Mode, q: string): { clips: number; snips: number; files: number } {
  if (mode === "file") return { clips: 0, snips: 0, files: q ? 15 : 0 };
  if (mode === "clip") return { clips: 9, snips: 0, files: 0 };
  if (mode === "snip") return { clips: 0, snips: 20, files: 0 };
  if (mode === "all") return q ? { clips: 3, snips: 3, files: 6 } : { clips: 3, snips: 0, files: 0 };
  return { clips: 0, snips: 0, files: 0 };
}

export interface Group { title: string; items: Item[] }
export function groupsFor(mode: Mode, q: string, clips: Clip[], snips: Snippet[], files: FileHit[]): Group[] {
  if (MODES[mode].soon) return [];
  const cmds = COMMANDS.filter((c) => matchesCmd(c, q));
  const g: Group[] = [];
  if (mode === "file") g.push({ title: "文件", items: files.map(fileItem) });
  else if (mode === "clip") g.push({ title: "剪贴板", items: clips.map(clipItem) });
  else if (mode === "snip") g.push({ title: "文本片段", items: snips.map(snipItem) });
  else if (mode === "cmd") g.push({ title: "命令", items: cmds });
  else if (mode === "todo") g.push({ title: "待办", items: [todoItem(q)] });
  else if (!q) g.push({ title: "最近复制", items: clips.map(clipItem) }, { title: "命令", items: cmds });
  else g.push(
    { title: "文本片段", items: snips.map(snipItem) },
    { title: "文件", items: files.map(fileItem) },
    { title: "剪贴板", items: clips.map(clipItem) },
    { title: "命令", items: cmds.slice(0, 3) },
  );
  return g.filter((x) => x.items.length);
}
