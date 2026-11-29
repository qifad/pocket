import { useLayoutEffect, useRef } from "react";
import { anim } from "../lib/motion";

/** Text whose changed characters roll vertically (counts, timers). */
export function Roll({ value, className = "" }: { value: string; className?: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const prev = useRef<string | null>(null);
  useLayoutEffect(() => {
    const el = ref.current!;
    const old = prev.current;
    prev.current = value;
    const dir = old !== null && Number(value) < Number(old) ? -1 : 1;
    const chars = [...value];
    while (el.children.length < chars.length) {
      const d = document.createElement("span");
      d.className = "d";
      d.innerHTML = '<span class="cur"></span>';
      el.appendChild(d);
    }
    while (el.children.length > chars.length) el.lastElementChild!.remove();
    chars.forEach((c, i) => {
      const slot = el.children[i] as HTMLElement;
      const cur = slot.querySelector<HTMLElement>(".cur")!;
      if (cur.textContent === c) return;
      if (old === null || cur.textContent === "") { cur.textContent = c; return; }
      cur.className = "old";
      const nw = document.createElement("span");
      nw.className = "cur";
      nw.textContent = c;
      slot.appendChild(nw);
      anim(cur, [{ transform: "none", opacity: 1 }, { transform: `translateY(${-75 * dir}%)`, opacity: 0, filter: "blur(2px)" }], { fill: "forwards" }).finished.then(() => cur.remove(), () => cur.remove());
      anim(nw, [{ transform: `translateY(${75 * dir}%)`, opacity: 0, filter: "blur(2px)" }, { transform: "none", opacity: 1, filter: "blur(0)" }]);
    });
  }, [value]);
  return <span ref={ref} className={`roll ${className}`} aria-label={value} />;
}
