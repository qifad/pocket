import { ReactNode, useEffect, useRef, useState } from "react";
import { pop } from "../lib/motion";

/** Destructive action that needs a second click within 3 s; the label changes to ask for it. */
export function ConfirmButton({ children, confirmText, onConfirm, className = "btn danger" }: {
  children: ReactNode;
  confirmText: string;
  onConfirm: () => void;
  className?: string;
}) {
  const [armed, setArmed] = useState(false);
  const ref = useRef<HTMLButtonElement>(null);
  const timer = useRef(0);
  useEffect(() => () => clearTimeout(timer.current), []);
  return (
    <button ref={ref} className={`${className} ${armed ? "armed" : ""}`}
      onClick={() => {
        if (armed) { clearTimeout(timer.current); setArmed(false); onConfirm(); return; }
        setArmed(true);
        pop(ref.current, 0.94);
        timer.current = window.setTimeout(() => setArmed(false), 3000);
      }}>
      {armed ? confirmText : children}
    </button>
  );
}
