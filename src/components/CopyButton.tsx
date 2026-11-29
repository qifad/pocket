import { Check, Copy } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useMorphText } from "../lib/motion";

/** Button whose copy icon flips into a check and label changes to "已复制" for a moment. */
export function CopyButton({ onCopy, label = "复制", doneLabel = "已复制", primary = false, title }: {
  onCopy: () => Promise<unknown>;
  label?: string;
  doneLabel?: string;
  primary?: boolean;
  title?: string;
}) {
  const [done, setDone] = useState(false);
  const lab = useRef<HTMLSpanElement>(null);
  const timer = useRef<number>(0);
  useMorphText(lab, done ? doneLabel : label, { width: true, dir: done ? 1 : -1 });
  useEffect(() => () => clearTimeout(timer.current), []);
  return (
    <button className={`btn ${primary ? "primary" : ""} ${done ? "done" : ""}`} title={title}
      onClick={async () => {
        await onCopy();
        setDone(true);
        clearTimeout(timer.current);
        timer.current = window.setTimeout(() => setDone(false), 1500);
      }}>
      <span className="swap"><Copy className="a" /><Check className="b" /></span>
      <span className="lab" ref={lab}>{done ? doneLabel : label}</span>
    </button>
  );
}
