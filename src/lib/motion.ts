/**
 * Motion helpers. Every animation goes through `anim()` so it uses one of the three
 * spring curves defined in tokens.css and respects "reduce motion".
 */
import { DependencyList, RefObject, useLayoutEffect, useRef } from "react";

export const reducedMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

const FIXED = {
  out: "cubic-bezier(0.16, 1, 0.3, 1)",
  in: "cubic-bezier(0.4, 0, 1, 1)",
  inout: "cubic-bezier(0.65, 0, 0.35, 1)",
} as const;
export type Ease = "snappy" | "smooth" | "bouncy" | keyof typeof FIXED;
export const DUR: Record<Ease, number> = { snappy: 440, smooth: 500, bouncy: 730, out: 320, in: 160, inout: 600 };

let springs: Record<string, string> | null = null;
function easing(e: Ease): string {
  if (e in FIXED) return FIXED[e as keyof typeof FIXED];
  if (!springs) {
    const rs = getComputedStyle(document.documentElement);
    springs = Object.fromEntries(["snappy", "smooth", "bouncy"].map((k) => [k, rs.getPropertyValue(`--spring-${k}`).trim() || "ease-out"]));
  }
  return springs[e];
}

export interface AnimOpts { ease?: Ease; dur?: number; delay?: number; fill?: FillMode }
export function anim(el: Element, kf: Keyframe[], o: AnimOpts = {}): Animation {
  const e = o.ease ?? "snappy";
  const rm = reducedMotion();
  return el.animate(kf, {
    duration: rm ? 1 : o.dur ?? DUR[e],
    easing: easing(e),
    delay: rm ? 0 : o.delay ?? 0,
    fill: o.fill ?? "backwards",
  });
}

export const ENTER: Keyframe[] = [
  { opacity: 0, transform: "translateY(6px) scale(.985)", filter: "blur(4px)" },
  { opacity: 1, transform: "none", filter: "blur(0)" },
];

export function pop(el: Element | null | undefined, s = 0.8) {
  if (!el) return;
  anim(el, [{ transform: "scale(1)" }, { transform: `scale(${s})`, offset: 0.25 }, { transform: "scale(1.12)", offset: 0.6 }, { transform: "scale(1)" }], { ease: "out", dur: 460 });
}

/** Move a sliding indicator (selection highlight, nav pill, segmented thumb) onto `target`. */
export function placeIndicator(ind: HTMLElement, target: HTMLElement | null | undefined, instant = false) {
  if (!target) { ind.style.opacity = "0"; return; }
  if (instant) ind.style.transition = "none";
  ind.style.opacity = "1";
  ind.style.transform = `translate(${target.offsetLeft}px, ${target.offsetTop}px)`;
  ind.style.width = `${target.offsetWidth}px`;
  ind.style.height = `${target.offsetHeight}px`;
  if (instant) { void ind.offsetHeight; ind.style.transition = ""; }
}

/**
 * FLIP for keyed children (`data-key`): moved items glide from their previous spot,
 * new items fade/blur in with a small stagger.
 */
export function useFlip(ref: RefObject<HTMLElement | null>, deps: DependencyList, stagger = 18) {
  const prev = useRef<Map<string, DOMRect> | null>(null);
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    const next = new Map<string, DOMRect>();
    let n = 0;
    root.querySelectorAll<HTMLElement>("[data-key]").forEach((el) => {
      const key = el.dataset.key!;
      const a = el.getBoundingClientRect();
      next.set(key, a);
      const b = prev.current?.get(key);
      // A row being dragged is positioned by the pointer, not animated.
      if (el.classList.contains("dragging")) {
        // nothing
      } else if (b) {
        const dx = b.left - a.left, dy = b.top - a.top;
        if (Math.abs(dx) + Math.abs(dy) > 0.5) anim(el, [{ transform: `translate(${dx}px, ${dy}px)` }, { transform: "translate(0, 0)" }]);
      } else {
        anim(el, ENTER, { ease: "smooth", delay: n++ * stagger });
      }
    });
    prev.current = next;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
}

/** Animate an element's height whenever `deps` change its content. */
export function useAnimatedHeight(ref: RefObject<HTMLElement | null>, deps: DependencyList) {
  const prevH = useRef<number | null>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const running = el.getAnimations().filter((a) => a.playState === "running");
    const from = running.length ? el.getBoundingClientRect().height : prevH.current;
    running.forEach((a) => a.cancel());
    const to = el.getBoundingClientRect().height;
    prevH.current = to;
    if (from != null && Math.abs(from - to) > 1) anim(el, [{ height: `${from}px` }, { height: `${to}px` }], { ease: "smooth" });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
}

/** Cross-fade + slight lift when a text node changes; optionally morphs width too. */
export function useMorphText(ref: RefObject<HTMLElement | null>, text: string, { width = false, dir = 1 } = {}) {
  const prev = useRef<{ text: string; w: number } | null>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const w1 = el.getBoundingClientRect().width;
    const p = prev.current;
    prev.current = { text, w: w1 };
    if (!p || p.text === text) return;
    if (width && Math.abs(p.w - w1) > 0.5) anim(el, [{ width: `${p.w}px` }, { width: `${w1}px` }]);
    anim(el, [{ opacity: 0, transform: `translateY(${6 * dir}px)`, filter: "blur(3px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { ease: "smooth" });
  }, [text]); // eslint-disable-line react-hooks/exhaustive-deps
}

/** Pointer-following glow for `.spot` cards. Attach once per window. */
export function installSpotlight() {
  document.addEventListener("pointermove", (e) => {
    const el = (e.target as Element | null)?.closest?.<HTMLElement>(".spot");
    if (!el) return;
    const r = el.getBoundingClientRect();
    el.style.setProperty("--px", `${e.clientX - r.left}px`);
    el.style.setProperty("--py", `${e.clientY - r.top}px`);
  });
}
