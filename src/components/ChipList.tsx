import { X } from "lucide-react";
import { useState } from "react";
import { anim } from "../lib/motion";

/** Editable list of short strings shown as removable chips, with an inline "+ add" field. */
export function ChipList({ items, onChange, placeholder, normalize = (s) => s.trim(), mono = false }: {
  items: string[];
  onChange: (items: string[]) => void;
  placeholder: string;
  normalize?: (s: string) => string;
  mono?: boolean;
}) {
  const [text, setText] = useState("");
  const add = () => {
    const v = normalize(text);
    if (v && !items.some((a) => a.toLowerCase() === v.toLowerCase())) onChange([...items, v]);
    setText("");
  };
  return (
    <div className="chips">
      {items.map((a) => (
        <span key={a} className={`chip ${mono ? "mono" : ""}`} title={a}
          ref={(el) => { if (el && !el.dataset.in) { el.dataset.in = "1"; anim(el, [{ transform: "scale(.7)", opacity: 0 }, { transform: "none", opacity: 1 }], { ease: "bouncy" }); } }}>
          <span className="chip-t">{a}</span>
          <button title={`移除 ${a}`} onClick={() => onChange(items.filter((x) => x !== a))}><X /></button>
        </span>
      ))}
      <input className="chip-add" value={text} placeholder={placeholder} onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => { if (e.key === "Enter") add(); }} onBlur={add} />
    </div>
  );
}
