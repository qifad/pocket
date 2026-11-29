import { Keyboard } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { accelParts, api } from "../lib/api";
import { anim, pop } from "../lib/motion";

const MOD_KEYS = new Set(["ControlLeft", "ControlRight", "AltLeft", "AltRight", "ShiftLeft", "ShiftRight", "MetaLeft", "MetaRight"]);

/** Turn a keydown into an accelerator string for the global-shortcut plugin, or null if incomplete. */
export function accelFromEvent(e: KeyboardEvent): string | null {
  if (MOD_KEYS.has(e.code)) return null;
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean) as string[];
  const isFn = /^F\d{1,2}$/.test(e.code);
  if (!mods.length && !isFn) return null; // a bare letter would hijack normal typing
  return [...mods, e.code].join("+");
}

/**
 * Click, then press a combination. While recording, the current global shortcut is released
 * so pressing it doesn't open the launcher.
 */
export function ShortcutRecorder({ value, onCommit }: { value: string; onCommit: (accel: string) => Promise<boolean> }) {
  const [recording, setRecording] = useState(false);
  const [preview, setPreview] = useState<string[]>([]);
  const ref = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!recording) return;
    api.pauseShortcut(true).catch(() => {});
    let done = false;
    const finish = async (accel: string | null) => {
      if (done) return;
      done = true;
      setRecording(false);
      setPreview([]);
      const ok = accel ? await onCommit(accel) : false;
      if (!ok) await api.pauseShortcut(false).catch(() => {});
      if (ok) pop(ref.current, 0.92);
      else if (accel && ref.current) ref.current.animate([{ transform: "translateX(0)" }, { transform: "translateX(-5px)" }, { transform: "translateX(5px)" }, { transform: "translateX(-3px)" }, { transform: "translateX(0)" }], { duration: 380 });
    };
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey) return void finish(null);
      const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean) as string[];
      setPreview(mods);
      const accel = accelFromEvent(e);
      if (accel) finish(accel);
    };
    const onUp = (e: KeyboardEvent) => setPreview([e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean) as string[]);
    const onBlur = () => finish(null);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("keyup", onUp, true);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("keyup", onUp, true);
      window.removeEventListener("blur", onBlur);
      if (!done) api.pauseShortcut(false).catch(() => {});
    };
  }, [recording]); // eslint-disable-line react-hooks/exhaustive-deps

  const keys = recording ? preview : accelParts(value);
  const unset = !recording && !keys.length;
  return (
    <button ref={ref} className={`recorder ${recording ? "rec" : ""}`} onClick={() => setRecording((r) => !r)}
      title={recording ? "按 Esc 取消" : "点击后按下新的快捷键"}>
      <Keyboard />
      {recording && !keys.length ? <span className="rec-hint">按下新的快捷键…</span> : null}
      {unset && <span className="rec-hint">未设置</span>}
      {keys.map((k, i) => (
        <span key={k + i} className="kbd big" ref={(el) => { if (el && recording) anim(el, [{ transform: "scale(.6)", opacity: 0 }, { transform: "none", opacity: 1 }], { ease: "bouncy" }); }}>{k}</span>
      ))}
    </button>
  );
}
