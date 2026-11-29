import { Check, LucideIcon, TriangleAlert } from "lucide-react";
import { ReactNode, createContext, useCallback, useContext, useLayoutEffect, useRef, useState } from "react";
import { anim } from "../lib/motion";

interface ToastOpts { icon?: LucideIcon; tone?: "info" | "error"; undo?: () => void }
interface Item extends ToastOpts { id: number; msg: ReactNode }

const Ctx = createContext<(msg: ReactNode, o?: ToastOpts) => void>(() => {});
export const useToast = () => useContext(Ctx);

let nextId = 1;
export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<Item[]>([]);
  const push = useCallback((msg: ReactNode, o: ToastOpts = {}) => setItems((xs) => [...xs, { id: nextId++, msg, ...o }]), []);
  const remove = (id: number) => setItems((xs) => xs.filter((x) => x.id !== id));
  return (
    <Ctx.Provider value={push}>
      {children}
      <div className="toast-host">{items.map((t) => <ToastItem key={t.id} item={t} onGone={() => remove(t.id)} />)}</div>
    </Ctx.Provider>
  );
}

function ToastItem({ item, onGone }: { item: Item; onGone: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const closing = useRef(false);
  const close = () => {
    if (closing.current || !ref.current) return;
    closing.current = true;
    anim(ref.current, [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "translateY(8px) scale(.94)", filter: "blur(4px)" }], { ease: "in", dur: 180, fill: "forwards" })
      .finished.then(onGone, onGone);
  };
  useLayoutEffect(() => {
    anim(ref.current!, [{ opacity: 0, transform: "translateY(16px) scale(.86)", filter: "blur(6px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "bouncy" });
    const t = setTimeout(close, item.undo ? 3800 : item.tone === "error" ? 4200 : 2400);
    return () => clearTimeout(t);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const Icon = item.icon ?? (item.tone === "error" ? TriangleAlert : Check);
  return (
    <div ref={ref} className={`toast ${item.tone === "error" ? "error" : ""}`} role="status">
      <span className="t-ic"><Icon /></span>
      <span className="t-msg">{item.msg}</span>
      {item.undo && <button className="t-undo" onClick={() => { item.undo!(); close(); }}>撤销</button>}
    </div>
  );
}
