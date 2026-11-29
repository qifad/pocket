import { getCurrentWindow } from "@tauri-apps/api/window";
import { Camera, Check, Copy, Download, FolderOpen, Pin, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useToast } from "../components/Toast";
import { Settings, Shot, accelText, api, errMsg, useLive } from "../lib/api";
import { assetUrl, relTime } from "../lib/clip";
import { useFlip } from "../lib/motion";

export function ShotsPage({ settings }: { settings: Settings }) {
  const toast = useToast();
  const [shots] = useLive(() => api.shotsList(), [], ["shots-changed"]);
  const [dir, setDir] = useState("");
  const grid = useRef<HTMLDivElement>(null);
  useFlip(grid, [shots], 25);
  useEffect(() => { api.shotDir().then(setDir); }, [settings.screenshotDir]);

  const shortcut = settings.shortcuts.shot;
  const capture = async () => {
    await getCurrentWindow().minimize(); // so the screenshot shows what's behind Pocket
    setTimeout(() => api.ocrStart("shot"), 250);
  };
  const act = async (fn: () => Promise<unknown>, ok: string) => {
    try { await fn(); toast(ok); } catch (e) { toast(errMsg(e), { tone: "error" }); }
  };
  const list = shots ?? [];

  return (
    <div className="shots-page">
      <div className="shots-head">
        <button className="btn primary" onClick={capture}><Camera />截图{shortcut && <span className="kbd on-accent">{accelText(shortcut)}</span>}</button>
        <div className="shots-dir" title={dir}><FolderOpen />保存到 <span className="mono">{dir}</span></div>
        <button className="btn" onClick={() => api.shotOpenDir().catch((e) => toast(errMsg(e), { tone: "error" }))}>打开文件夹</button>
      </div>
      <div className="shots-grid scroll" ref={grid}>
        {shots && !list.length && (
          <div className="clip-empty" data-key="empty">
            <Camera /><span>按 {shortcut ? accelText(shortcut) : "截图按钮"} 截图：拖动框选，或单击选中一个窗口；回车复制，Ctrl+S 保存</span>
          </div>
        )}
        {list.map((s) => <ShotCard key={s.id} shot={s} act={act} />)}
      </div>
    </div>
  );
}

function ShotCard({ shot: s, act }: { shot: Shot; act: (fn: () => Promise<unknown>, ok: string) => void }) {
  const [armed, setArmed] = useState(false);
  return (
    <div className="shot-card spot" data-key={s.id}>
      <div className="shot-img" onDoubleClick={() => api.openFile(s.path)} title="双击用默认程序打开">
        <img src={assetUrl(s.path)} alt="" draggable={false} loading="lazy" />
        <div className="shot-actions">
          <button className="btn icon" title="复制" onClick={() => act(() => api.shotCopy(s.id), "已复制到剪贴板")}><Copy /></button>
          <button className="btn icon" title="钉到屏幕" onClick={() => act(() => api.shotPin(s.id), "已钉到屏幕")}><Pin /></button>
          <button className="btn icon" title="保存为文件" onClick={() => act(() => api.shotSave(s.id), "已保存")}><Download /></button>
          <button className={`btn icon ${armed ? "armed" : ""}`} title={armed ? "再点一次删除" : "删除"}
            onClick={() => { if (armed) act(() => api.shotDelete(s.id), "已删除"); else { setArmed(true); setTimeout(() => setArmed(false), 2500); } }}><Trash2 /></button>
        </div>
      </div>
      <div className="shot-meta">
        <span>{s.width} × {s.height}</span>
        <span>{relTime(s.createdAt)}</span>
        {s.savedPath && <span className="saved" title={s.savedPath}><Check />已保存</span>}
      </div>
    </div>
  );
}
