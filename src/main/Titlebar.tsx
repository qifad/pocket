import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useMorphText } from "../lib/motion";

export function Titlebar({ title, dir }: { title: string; dir: number }) {
  const h = useRef<HTMLHeadingElement>(null);
  useMorphText(h, title, { width: true, dir });
  const [maxed, setMaxed] = useState(false);
  useEffect(() => {
    const w = getCurrentWindow();
    w.isMaximized().then(setMaxed);
    const un = w.onResized(() => w.isMaximized().then(setMaxed));
    return () => { un.then((f) => f()); };
  }, []);
  const w = getCurrentWindow();
  return (
    <header className="titlebar" data-tauri-drag-region>
      <h3 ref={h} data-tauri-drag-region>{title}</h3>
      <div className="grow" data-tauri-drag-region />
      <div className="win-ctl">
        <button title="最小化" onClick={() => w.minimize()}><Minus /></button>
        <button title={maxed ? "还原" : "最大化"} onClick={() => w.toggleMaximize()}>{maxed ? <Copy className="restore" /> : <Square />}</button>
        <button title="关闭" className="close" onClick={() => w.close()}><X /></button>
      </div>
    </header>
  );
}
