import { convertFileSrc } from "@tauri-apps/api/core";
import { Code, Files, Image, Link, LucideIcon, Type } from "lucide-react";
import { Clip } from "./api";

export type Look = "text" | "code" | "link" | "image" | "files";

const CODE_RE = /(^\s*(import|export|const|let|var|function|def|class|public|private|protected|static|return|if|for|while|#include|using|fn|func|SELECT|INSERT|UPDATE|git|npm|cargo)\b)|=>|::|[{};]\s*$|^\s{2,}\S|<\/?[a-z][\w-]*[\s>]/im;

/** How a clip should be presented: plain text is split into link / code / text. */
export function lookOf(c: Pick<Clip, "kind" | "text">): Look {
  if (c.kind !== "text") return c.kind;
  const s = (c.text ?? "").trim();
  if (/^https?:\/\/\S+$/i.test(s)) return "link";
  if (CODE_RE.test(s)) return "code";
  return "text";
}

export const LOOK_ICON: Record<Look, LucideIcon> = { text: Type, code: Code, link: Link, image: Image, files: Files };

const fileName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

/** One-line title for lists. */
export function clipTitle(c: Clip): string {
  if (c.kind === "image") return `图片 ${c.width ?? "?"} × ${c.height ?? "?"}`;
  if (c.kind === "files") {
    const files = (c.text ?? "").split("\n");
    return files.length > 1 ? `${fileName(files[0])} 等 ${files.length} 个文件` : fileName(files[0]);
  }
  return (c.text ?? "").replace(/\s+/g, " ").trim().slice(0, 200);
}

export const assetUrl = (path: string | null) => (path ? convertFileSrc(path) : "");

const FRIENDLY: Record<string, string> = {
  code: "VS Code", chrome: "Chrome", msedge: "Edge", firefox: "Firefox", explorer: "资源管理器", wechat: "微信", weixin: "微信", qq: "QQ",
  "notepad++": "Notepad++", notepad: "记事本", idea64: "IntelliJ IDEA", rider64: "Rider", blender: "Blender", windowsterminal: "终端",
  powershell: "PowerShell", cmd: "命令提示符", winword: "Word", excel: "Excel", powerpnt: "PowerPoint", telegram: "Telegram", pocket: "Pocket",
  snippingtool: "截图工具", screenclippinghost: "截图工具", obsidian: "Obsidian", "cloudmusic": "网易云音乐", steamwebhelper: "Steam",
};
export function sourceName(src: string | null): string {
  if (!src) return "未知来源";
  const k = src.toLowerCase();
  if (k.startsWith("godot")) return "Godot";
  if (k.startsWith("tmodloader") || k === "terraria") return "Terraria";
  return FRIENDLY[k] ?? src;
}

export function relTime(ms: number, now = Date.now()): string {
  const d = Math.max(0, now - ms) / 1000;
  if (d < 45) return "刚刚";
  if (d < 3600) return `${Math.round(d / 60)} 分钟前`;
  const t = new Date(ms), n = new Date(now);
  const hm = t.toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit", hour12: false });
  if (t.toDateString() === n.toDateString()) return d < 3 * 3600 ? `${Math.round(d / 3600)} 小时前` : `今天 ${hm}`;
  const y = new Date(now - 86_400_000);
  if (t.toDateString() === y.toDateString()) return `昨天 ${hm}`;
  return t.getFullYear() === n.getFullYear() ? `${t.getMonth() + 1}月${t.getDate()}日 ${hm}` : t.toLocaleDateString("zh-CN");
}

export function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 ** 2) return `${(n / 1024).toFixed(n < 10 * 1024 ? 1 : 0)} KB`;
  if (n < 1024 ** 3) return `${(n / 1024 ** 2).toFixed(1)} MB`;
  return `${(n / 1024 ** 3).toFixed(2)} GB`;
}

export function clipSize(c: Clip): string {
  if (c.kind === "image") return `${c.width} × ${c.height} · ${fmtBytes(c.size)}`;
  if (c.kind === "files") return `${c.size} 个文件`;
  const t = c.text ?? "";
  const lines = t.split("\n").length;
  return `${[...t].length} 个字符${lines > 1 ? ` · ${lines} 行` : ""}`;
}
