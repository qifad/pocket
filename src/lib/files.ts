import { AppWindow, Box, File, FileArchive, FileAudio, FileCode, FileImage, FileSpreadsheet, FileText, FileVideo, Folder, LucideIcon } from "lucide-react";

const GROUPS: [LucideIcon, string][] = [
  [FileImage, "png jpg jpeg gif webp bmp ico svg psd tga dds aseprite ase kra"],
  [FileCode, "rs ts tsx js jsx mjs cs gd gdshader py java kt kts c h cpp hpp go lua json toml yaml yml xml html css scss sh ps1 bat sql csproj sln tscn tres godot gradle hjson"],
  [FileText, "txt md markdown log ini cfg conf rtf doc docx pdf csv"],
  [FileSpreadsheet, "xls xlsx ods"],
  [FileArchive, "zip rar 7z tar gz bz2 xz tmod"],
  [FileAudio, "mp3 wav flac ogg m4a aac"],
  [FileVideo, "mp4 mkv mov avi webm flv"],
  [AppWindow, "exe msi lnk appx"],
  [Box, "blend fbx obj gltf glb stl dae"],
];
const BY_EXT = new Map<string, LucideIcon>(GROUPS.flatMap(([icon, exts]) => exts.split(" ").map((e) => [e, icon] as [string, LucideIcon])));

export function fileIcon(name: string, isDir: boolean): LucideIcon {
  if (isDir) return Folder;
  const i = name.lastIndexOf(".");
  return (i > 0 && BY_EXT.get(name.slice(i + 1).toLowerCase())) || File;
}

/** Folder that contains `path`, with the user's home shortened to "~". */
export function parentDir(path: string): string {
  const i = path.lastIndexOf("\\");
  const dir = i > 2 ? path.slice(0, i) : path.slice(0, 3);
  return dir.replace(/^C:\\Users\\[^\\]+/i, "~");
}
