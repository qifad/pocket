import { MouseEvent, ReactNode, useEffect, useLayoutEffect, useRef } from "react";
import { placeIndicator } from "../lib/motion";

export interface SegOption<T extends string> { value: T; label: ReactNode; icon?: ReactNode }

/** Segmented control whose thumb slides between options on a spring. */
export function Segmented<T extends string>({ value, options, onChange, className = "" }: {
  value: T;
  options: SegOption<T>[];
  onChange: (v: T, dir: number, e: MouseEvent) => void;
  className?: string;
}) {
  const root = useRef<HTMLDivElement>(null);
  const thumb = useRef<HTMLSpanElement>(null);
  const first = useRef(true);
  const place = (instant: boolean) => {
    const btn = root.current?.querySelector<HTMLElement>(`button[data-v="${value}"]`);
    if (thumb.current) placeIndicator(thumb.current, btn, instant);
  };
  useLayoutEffect(() => { place(first.current); first.current = false; }, [value]); // eslint-disable-line react-hooks/exhaustive-deps
  // Fonts load after first layout; snap the thumb to the final button widths.
  useEffect(() => { document.fonts?.ready.then(() => place(true)); }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const idx = options.findIndex((o) => o.value === value);
  return (
    <div className={`seg ${className}`} ref={root} role="radiogroup">
      <span className="thumb" ref={thumb} />
      {options.map((o, i) => (
        <button key={o.value} data-v={o.value} className={o.value === value ? "on" : ""} role="radio" aria-checked={o.value === value}
          onClick={(e) => o.value !== value && onChange(o.value, Math.sign(i - idx), e)}>
          {o.icon}{o.label}
        </button>
      ))}
    </div>
  );
}
