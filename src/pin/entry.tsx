import "../styles/setup";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { X } from "lucide-react";
import React, { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import { api } from "../lib/api";
import { anim } from "../lib/motion";

/** An always-on-top copy of a screenshot region. Drag to move, wheel to fade, Esc / double-click to close. */
function PinView() {
  const [src, setSrc] = useState("");
  const [opacity, setOpacity] = useState(1);
  const win = getCurrentWindow();
  const close = () => {
    const el = document.querySelector(".pin");
    if (el) anim(el, [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "scale(.94)" }], { ease: "in", dur: 160, fill: "forwards" }).finished.then(() => win.close());
    else win.close();
  };
  useEffect(() => {
    api.pinSrc().then(async (p) => {
      if (!p) return win.close();
      const url = convertFileSrc(p);
      const img = new Image();
      img.src = url;
      try { await img.decode(); } catch { /* still show */ }
      setSrc(url);
      await win.show();
      const el = document.querySelector(".pin");
      if (el) anim(el, [{ opacity: 0, transform: "scale(.9)" }, { opacity: 1, transform: "none" }], { ease: "bouncy" });
    });
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") close(); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className="pin" style={{ opacity }} onDoubleClick={close}
      onWheel={(e) => setOpacity((o) => Math.min(1, Math.max(0.25, o - Math.sign(e.deltaY) * 0.08)))}
      onMouseDown={(e) => { if (e.button === 0 && !(e.target as HTMLElement).closest("button")) win.startDragging(); }}>
      {src && <img src={src} alt="" draggable={false} />}
      <button className="pin-x" title="关闭（Esc）" onClick={close}><X /></button>
    </div>
  );
}

const style = document.createElement("style");
style.textContent = `
  html, body, #root { background: transparent; height: 100%; }
  .pin { position: relative; width: 100%; height: 100%; cursor: move; transition: opacity .15s; }
  .pin img { display: block; width: 100%; height: 100%; pointer-events: none; }
  .pin-x { position: absolute; right: 6px; top: 6px; width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center;
    background: rgb(20 20 30 / .7); color: #fff; opacity: 0; transform: scale(.7); transition: opacity .15s, transform var(--dur-bouncy) var(--spring-bouncy); }
  .pin:hover .pin-x { opacity: 1; transform: none; }
  .pin-x svg.lucide { width: 12px; height: 12px; }
`;
document.head.appendChild(style);

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <PinView />
  </React.StrictMode>,
);
