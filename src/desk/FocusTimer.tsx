import { Coffee, Pause, Play, RotateCcw, SkipForward, Square } from "lucide-react";
import { useId, useRef } from "react";
import { Roll } from "../components/Roll";
import { useToast } from "../components/Toast";
import { errMsg } from "../lib/api";
import { FocusAction, FocusState, PHASE_LABEL, desk, fmtClock, useRemaining } from "../lib/desk";
import { anim, pop, useMorphText } from "../lib/motion";

const R = 15;
const C = 2 * Math.PI * R;

/** Progress ring; the stroke drains as the phase runs. */
export function Ring({ s, left, size = 38 }: { s: FocusState | null; left: number; size?: number }) {
  const frac = s && s.totalMs ? left / s.totalMs : 1;
  // Per-instance gradient ids: a url(#id) pointing into a hidden (display:none) svg paints nothing.
  const id = useId().replace(/:/g, "");
  const rest = s?.phase === "break" || s?.phase === "long";
  return (
    <svg className={`ring ph-${s?.phase ?? "idle"}`} viewBox="0 0 38 38" width={size} height={size}>
      <defs>
        <linearGradient id={`g${id}`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#6a68f2" /><stop offset=".55" stopColor="#9a62f0" /><stop offset="1" stopColor="#e06fc4" />
        </linearGradient>
        <linearGradient id={`b${id}`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#34c38f" /><stop offset="1" stopColor="#2aa3c9" />
        </linearGradient>
      </defs>
      <circle className="bg" cx="19" cy="19" r={R} />
      <circle className="fg" cx="19" cy="19" r={R} strokeDasharray={C} strokeDashoffset={C * (1 - frac)} stroke={`url(#${rest ? "b" : "g"}${id})`} />
    </svg>
  );
}

export function useFocusLabel(s: FocusState | null) {
  if (!s) return "";
  if (s.phase === "idle") return s.today ? `今天已完成 ${s.today} 个专注` : "开始一段专注吧";
  if (!s.running) return `${PHASE_LABEL[s.phase]} · 已暂停`;
  return s.phase === "focus" ? `专注中 · 今天第 ${s.today + 1} 个` : `${PHASE_LABEL[s.phase]} · 站起来走走`;
}

/** Ring, rolling digits, and play / skip / stop. */
export function FocusTimer({ s, large = false, focusMinutes, breakMinutes = 5 }: { s: FocusState | null; large?: boolean; focusMinutes: number; breakMinutes?: number }) {
  const toast = useToast();
  const left = useRemaining(s);
  const lbl = useRef<HTMLDivElement>(null);
  const label = useFocusLabel(s);
  useMorphText(lbl, label);
  const idle = !s || s.phase === "idle";
  const shown = idle ? focusMinutes * 60_000 : left;
  const act = (a: FocusAction, el?: Element | null) => {
    pop(el, 0.75);
    desk.focusControl(a).catch((e) => toast(errMsg(e), { tone: "error" }));
  };
  return (
    <div className={`focus ${large ? "large" : ""} ${s?.running ? "" : "paused"} ph-${s?.phase ?? "idle"}`}>
      <Ring s={s} left={idle ? 1 : left} size={large ? 168 : 38} />
      <div className="grow">
        <div className="time"><Roll value={fmtClock(shown)} /></div>
        <div className="lbl" ref={lbl}>{label}</div>
      </div>
      <div className="focus-btns">
        {idle ? (
          <>
            <button className={`btn ${large ? "primary" : "ghost icon"}`} title="开始专注" onClick={(e) => act("start", e.currentTarget)}><Play />{large && "开始专注"}</button>
            {large && <button className="btn" title="休息一下" onClick={(e) => act("break", e.currentTarget)}><Coffee />休息 {breakMinutes} 分钟</button>}
          </>
        ) : (
          <>
            <button className={`btn ${large ? "primary" : "ghost icon"} ${s!.running ? "" : "done"}`} title={s!.running ? "暂停" : "继续"}
              onClick={(e) => act("toggle", e.currentTarget)}>
              <span className="swap"><Pause className="a" /><Play className="b" /></span>{large && (s!.running ? "暂停" : "继续")}
            </button>
            <button className="btn ghost icon" title={s!.phase === "focus" ? "跳过，直接休息" : "结束休息"} onClick={(e) => act("skip", e.currentTarget)}><SkipForward /></button>
            <button className="btn ghost icon" title="停止" onClick={(e) => {
              const svg = e.currentTarget.querySelector("svg");
              if (svg) anim(svg, [{ transform: "rotate(0)" }, { transform: "rotate(-90deg)" }, { transform: "rotate(0)" }], { ease: "smooth" });
              act("stop");
            }}>{large ? <Square /> : <RotateCcw />}</button>
          </>
        )}
      </div>
    </div>
  );
}
