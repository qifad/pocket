import { Camera, Clipboard, Eraser, FolderSearch, Layers, LucideIcon, ScanText, Settings, StickyNote, TextQuote } from "lucide-react";

export interface PageDef { id: string; label: string; icon: LucideIcon; milestone?: string; desc: string }

export const PAGES: PageDef[] = [
  { id: "clipboard", label: "剪贴板", icon: Clipboard, milestone: "M2", desc: "自动记录复制过的文本、图片和文件，可以搜索、置顶，一键粘贴回去。" },
  { id: "snippets", label: "文本片段", icon: TextQuote, milestone: "M2", desc: "用关键词快速插入常用文本，支持 {date}、{clipboard} 等变量。" },
  { id: "shots", label: "截图", icon: Camera, desc: "截图历史：复制、保存、钉到屏幕。" },
  { id: "ocr", label: "截图翻译", icon: ScanText, desc: "每次截图识别的原文、译文和截图都会保存在这里，可以搜索。" },
  { id: "notes", label: "便签与待办", icon: StickyNote, milestone: "M5", desc: "管理悬浮小组件里的便签、待办和专注记录。" },
  { id: "batch", label: "批量处理", icon: Layers, milestone: "M6", desc: "拖入文件，批量重命名，或转换图片、音频、视频格式。" },
  { id: "clean", label: "清理与空间", icon: Eraser, milestone: "M6", desc: "清理 Godot、Gradle、Blender 和系统的缓存，查看哪个文件夹最占空间。" },
  { id: "search", label: "文件搜索", icon: FolderSearch, desc: "按文件名搜索整台电脑。" },
];
export const SETTINGS_PAGE: PageDef = { id: "settings", label: "设置", icon: Settings, desc: "" };
export const ALL_PAGES = [...PAGES, SETTINGS_PAGE];
export const pageById = (id: string) => ALL_PAGES.find((p) => p.id === id) ?? PAGES[0];
