import { Component, createRef, Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from "react";
import { giveBack, wentOn } from "./focus";
import type { Row, Sessions, Status } from "./types";

/* How things move here: DESIGN.md, "Motion". Glide, Swap and Presence come from the kit of the skill `not-vibe-coded`. */

/** Has this person switched movement off? CSS asks by itself; anything started from here has to ask, each time. */
export const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
/** The text size of the settings is a zoom. Rectangles and the pointer come with it; widths and movements are written without it. */
export const zoom = () => parseFloat(document.documentElement.style.zoom) || 1;

/** One way of moving for the whole window: a spring that comes to rest without swinging past. It starts from where the thing is, at
    the speed it has, so what is interrupted turns round instead of jumping. The same shape and times as in styles.css. */
export const SPRING = "linear(0, 0.019, 0.066, 0.131, 0.204, 0.281, 0.357, 0.43, 0.499, 0.563, 0.62, 0.672, 0.718, 0.758, 0.794, 0.825, 0.852, 0.876, 0.896, 0.913, 0.928, 0.941, 0.952, 0.961, 0.969, 0.975, 0.981, 0.985, 0.989, 0.993, 0.996, 0.998, 1)";
const TIME = { s: 180, m: 280, l: 380 };
type Size = keyof typeof TIME;
/** `--k`: everything so many times slower, to look at it. */
const slow = () => Number(getComputedStyle(document.documentElement).getPropertyValue("--k")) || 1;
/** What only fades has done so when the thing it is on is almost there; what goes takes less than what comes. */
const fade = (size: Size): KeyframeAnimationOptions => ({ duration: TIME[size] * 0.67 * slow(), easing: SPRING });
const out = (size: Size): KeyframeAnimationOptions => ({ duration: TIME[size] * 0.6 * slow(), easing: SPRING });
export const appear = (el: Element, size: Size = "m") => el.animate([{ opacity: 0 }, {}], { ...fade(size), id: "appear" });

/** On its way: how far it was from its place when it started and how fast it went, for both directions (px, px per ms). */
interface Way { a: Animation; w: number; from: [number, number]; speed: [number, number] }
const ways = new WeakMap<Element, Way>();
const at = (x: number, v: number, w: number, t: number) => (x + (v + w * x) * t) * Math.exp(-w * t);
/** It stands in its place already; it is seen to come there from `x`, `y` px away, which is where it was a moment ago. */
export function glide(el: Element, x: number, y: number, size: Size = "m", more: Keyframe = {}) {
  const old = ways.get(el), t = Number(old?.a.currentTime ?? 0);
  // Its speed at this moment, from the same sum as below.
  const speed = [0, 1].map((i) => (!old || old.a.playState !== "running" ? 0 : (old.speed[i]! - old.w * (old.speed[i]! + old.w * old.from[i]!) * t) * Math.exp(-old.w * t))) as [number, number];
  old?.a.cancel();
  const ms = TIME[size] * slow(), w = 6.64 / ms, long = ms * 1.25, steps = 30;
  const path = Array.from({ length: steps + 1 }, (_, i): Keyframe => (i === steps ? { translate: "0px 0px", ...more } : { translate: `${at(x, speed[0], w, (long * i) / steps)}px ${at(y, speed[1], w, (long * i) / steps)}px`, ...more }));
  const a = el.animate(path, { duration: long, id: "glide" });
  ways.set(el, { a, w, from: [x, y], speed });
  return a;
}

/** From one height to another, for more than a line of text. What is around it makes room with it. */
export function resize(el: HTMLElement, from: number, to: number): Animation | undefined {
  if (from && Math.abs(from - to) > 30 && !still()) return el.animate([{ height: `${from}px` }, { height: `${to}px` }], { duration: TIME.m * slow(), easing: SPRING });
}

interface Place { el: HTMLElement; x: number; y: number; w: number; h: number; ink?: string }

/** A copy of what has just gone, that fades where it was. It can't be pressed, read aloud or found by its id. */
function ghost(was: Place, box: HTMLElement, to: Keyframe = {}) {
  const g = was.el.cloneNode(true) as HTMLElement;
  for (const e of [g, ...g.querySelectorAll<HTMLElement>("[id], [data-glide]")]) e.removeAttribute("id"), e.removeAttribute("data-glide");
  g.inert = true;
  g.setAttribute("aria-hidden", "true");
  Object.assign(g.style, { position: "absolute", left: `${was.x}px`, top: `${was.y}px`, width: `${was.w}px`, height: `${was.h}px`, margin: "0", pointerEvents: "none", ...(was.ink && { color: was.ink }) });
  box.append(g);
  const end = () => g.remove();
  g.animate([{ opacity: 1 }, { opacity: 0, ...to }], { ...out("s"), fill: "forwards" }).finished.then(end, end);
}

/** What was there when you came isn't news: for a moment after you go to another session, nothing arrives, it is there. */
let calm = performance.now() + 1000;
export const settling = () => void (calm = performance.now() + 500);
/** Give it to something that comes with an animation of the CSS. */
export function useCalm(ref: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    if (performance.now() < calm) for (const a of ref.current?.getAnimations() ?? []) a.finish();
  }, [ref]);
}

/** What changes its place is seen to go there. Mark each thing with `data-glide="its id"`, at any depth.
    `order` says when to look: put the ids in it, in their order. Nothing moves when only a text changes.
    `view`: another way to show the same things; from one to the other nothing travels.
    `put`: the one a person has just let go of. It is where they put it, the others make room. */
export class Glide extends Component<{ order: string; put?: string | null; view?: unknown; children: ReactNode; className?: string; style?: CSSProperties; role?: string; "aria-label"?: string }> {
  box = createRef<HTMLDivElement>();
  places() {
    const box = this.box.current!, o = box.getBoundingClientRect(), all = new Map<string, Place>(), z = zoom();
    for (const el of box.querySelectorAll<HTMLElement>("[data-glide]")) {
      const r = el.getBoundingClientRect();
      all.set(el.dataset.glide!, { el, x: (r.left - o.left) / z, y: (r.top - o.top) / z, w: r.width / z, h: r.height / z });
    }
    return all;
  }
  // Just before the page changes, so it includes a glide that is still on its way.
  getSnapshotBeforeUpdate(was: { order: string; view?: unknown }) {
    return was.order === this.props.order || was.view !== this.props.view || still() ? null : this.places();
  }
  componentDidUpdate(_: unknown, __: unknown, before: Map<string, Place> | null) {
    if (!before?.size) return;
    const box = this.box.current!;
    // Where each stands now, without the way it is still on.
    const ways = [...box.querySelectorAll("[data-glide]")].flatMap((el) => el.getAnimations().filter((a) => a.id === "glide"));
    const t = ways.map((a) => a.currentTime);
    for (const a of ways) a.finish();
    const now = this.places();
    ways.forEach((a, i) => (a.currentTime = t[i]!, a.play()));
    const came = [...now].filter(([k]) => !before.has(k)), went = [...before].filter(([k]) => !now.has(k));
    // Another list altogether: it is simply there.
    if (came.length > now.size / 2 && now.size > 2) return;
    // The one that goes farthest passes over the others.
    const way = ([k, p]: [string, Place]) => { const b = before.get(k); return b ? Math.abs(b.x - p.x) + Math.abs(b.y - p.y) : 0; };
    const far = Math.max(...[...now].map(way));
    for (const [k, p] of now) {
      const b = before.get(k);
      if (!b || k === this.props.put) continue;
      const [dx, dy] = [b.x - p.x, b.y - p.y], other = Math.abs(b.w - p.w) > 1;
      if (Math.abs(dx) + Math.abs(dy) < 1 && !other) continue;
      const mark = p.el.hasAttribute("data-mark");
      glide(p.el, dx, dy, "m", mark ? {} : { zIndex: way([k, p]) === far ? 1 : 0 });
      if (mark && other) p.el.animate([{ width: `${b.w}px` }, { width: `${p.w}px` }], { duration: TIME.m * slow(), easing: SPRING });
    }
    // The others make room first; then it is there.
    if (came.length <= 5) for (const [, p] of came) p.el.animate([{ opacity: 0 }, { opacity: 0, offset: 0.3 }, {}], { duration: TIME.m * slow(), easing: SPRING });
    if (went.length <= 5) for (const [, p] of went) ghost(p, box);
  }
  render() {
    const { order: _, put: __, view: ___, style, ...p } = this.props;
    return <div ref={this.box} {...p} style={{ position: "relative", ...style }} />;
  }
}

/** One thing in place of another, on the same spot: an icon that becomes a tick, "Send" that becomes "Stop". */
export class Swap extends Component<{ id: string; children: ReactNode }> {
  box = createRef<HTMLSpanElement>();
  getSnapshotBeforeUpdate(was: { id: string }): Place | null {
    const box = this.box.current!, el = box.firstElementChild as HTMLElement | null;
    if (was.id === this.props.id || !el || still()) return null;
    const o = box.getBoundingClientRect(), r = el.getBoundingClientRect(), z = zoom();
    return { el: el.cloneNode(true) as HTMLElement, x: (r.left - o.left) / z, y: (r.top - o.top) / z, w: r.width / z, h: r.height / z, ink: getComputedStyle(el).color };
  }
  componentDidUpdate(_: unknown, __: unknown, was: Place | null) {
    if (!was) return;
    const box = this.box.current!;
    box.firstElementChild!.animate([{ opacity: 0, scale: 0.8 }, {}], { duration: TIME.s * slow(), easing: SPRING });
    ghost(was, box, { scale: 0.8 });
  }
  render() {
    return <span ref={this.box} className="swap"><span key={this.props.id}>{this.props.children}</span></span>;
  }
}

/** Keeps something until its way out has ended. Give what you draw the `state` as `data-state` and the `ref`; the CSS does the rest. */
export function Presence({ show, children }: { show: boolean; children: (state: "open" | "closed", ref: RefObject<HTMLDivElement | null>) => ReactNode }) {
  const [here, setHere] = useState(show);
  const ref = useRef<HTMLDivElement>(null);
  const last = useRef(children);
  if (show) last.current = children; // while it goes, it shows what it showed
  if (show && !here) setHere(true);
  useLayoutEffect(() => {
    if (show) return;
    const all = ref.current?.getAnimations({ subtree: true }).filter((a) => a.effect?.getTiming().iterations !== Infinity) ?? [];
    let on = true;
    const end = () => on && setHere(false);
    if (all.length) void Promise.allSettled(all.map((a) => a.finished)).then(end);
    else end();
    return () => void (on = false);
  }, [show]);
  return here || show ? last.current(show ? "open" : "closed", ref) : null;
}

/** What stands left or right of the chat comes or goes: the chat moves over with it, instead of being somewhere else at once.
    `of` says what stands there. Give it the pane. */
export function useMovesOver(pane: RefObject<HTMLElement | null>, of: string) {
  const seen = () => {
    const dock = pane.current?.querySelector(".dock"), r = dock?.getBoundingClientRect();
    return dock && r ? { dock, x: (r.left + r.width / 2) / zoom() } : null;
  };
  const was = useRef(of);
  const from = useRef<{ x: number; until: number } | null>(null);
  // Where it is now, before the page changes.
  const before = was.current !== of ? seen() : null;
  const place = () => {
    const now = seen(), go = from.current;
    if (!now || !go) return;
    if (performance.now() > go.until) return void (from.current = null);
    const way = go.x - (now.x - moving(now.dock));
    for (const el of pane.current!.querySelectorAll(".dock, .reel")) glide(el, way, 0, "l");
  };
  useLayoutEffect(() => {
    if (was.current === of) return;
    was.current = of;
    if (!before || still() || performance.now() <= calm) return void (from.current = null);
    from.current = { x: before.x, until: performance.now() + 400 };
    place();
  });
  // Its new place is known only when the panels have their sizes, a step after the page has changed. This is told before it is painted.
  const eye = useRef<{ el: Element; o: ResizeObserver } | null>(null);
  useLayoutEffect(() => {
    const el = pane.current;
    if (el === (eye.current?.el ?? null)) return;
    eye.current?.o.disconnect();
    eye.current = el && { el, o: new ResizeObserver(place) };
    if (el) eye.current!.o.observe(el);
  });
}
/** How far it is from its place at this moment, in x. */
const moving = (el: Element) => parseFloat(getComputedStyle(el).translate) || 0;

/** Opens in its place and closes there: what is under it moves down for it, and up again. For everything that comes between other
    things: a question, a problem, the steps under a line. It can turn round half-way. */
export function Opens({ children, className }: { children: ReactNode; className?: string }) {
  const last = useRef({ children, on: !!children, time: 0 });
  // Open again while the old one still closes: the box turns round, but what is in it is new, like a second question after the first.
  if (children) last.current = { children, on: true, time: last.current.time + (last.current.on ? 0 : 1) };
  else last.current.on = false;
  return <Presence show={!!children}>{(state, ref) => <Unfold state={state} box={ref} className={className}><Fragment key={last.current.time}>{last.current.children}</Fragment></Unfold>}</Presence>;
}
function Unfold({ state, box, className, children }: { state: string; box: RefObject<HTMLDivElement | null>; className?: string; children: ReactNode }) {
  useCalm(box);
  return <div ref={box} data-state={state} inert={state === "closed"} className={`opens ${className ?? ""}`}><div>{children}</div></div>;
}

/** True once it has been so for a while: for what would be wrong to say in the moment before everything is there. */
export function useLasting(so: boolean, ms: number, key: unknown) {
  const [since, set] = useState<unknown>(null);
  useEffect(() => {
    set(null);
    if (!so) return;
    const id = setTimeout(() => set(key), ms);
    return () => clearTimeout(id);
  }, [so, ms, key]);
  return so && since === key;
}

/** Something that is on the page only while it's asked for, and still needs a way out: `of` stays what it was until that has ended.
    Give `open` to the dialog in it. */
export function Leaving<T>({ of, turns, children }: { of: T | null; /** Asked for again while it goes, it is the same one and turns round. Not for one that keeps what was typed in it. */ turns?: boolean; children: (of: T, open: boolean) => ReactNode }) {
  const [kept, keep] = useState({ of, on: of !== null, n: 0 });
  if (of !== null ? of !== kept.of || !kept.on : kept.on) keep(of !== null ? { of, on: true, n: kept.on || (turns && kept.of !== null) ? kept.n : kept.n + 1 } : { ...kept, on: false });
  useLayoutEffect(() => {
    if (kept.on || kept.of === null) return;
    const t = setTimeout(() => keep((k) => (k.on ? k : { ...k, of: null })), 400);
    return () => clearTimeout(t);
  }, [kept]);
  return kept.of !== null && <Kept key={kept.n}>{children(kept.of, kept.on)}</Kept>;
}
const Kept = ({ children }: { children: ReactNode }) => children;

/** The last thing that wasn't null: what a dialog shows while it goes. */
export function useLast<T>(now: T | null, first: T): T {
  const [last, set] = useState(now ?? first);
  if (now !== null && now !== last) set(now);
  return now ?? last;
}

/** For a dialog without a trigger of its own, as its `onCloseAutoFocus`: back to where you were, or to the message box. */
export function useBack(open: boolean): (e: Event) => void {
  const was = useRef<Element | null>(null), on = useRef(false), at = useRef(0);
  // Asked while drawing: once the dialog is there, its first field has the focus.
  if (open && !on.current) {
    const now = document.activeElement, menu = now?.closest("[role=menu]");
    was.current = menu ? document.getElementById(menu.getAttribute("aria-labelledby") ?? "") : now;
    at.current = wentOn();
  }
  on.current = open;
  const back = () => giveBack(at.current === wentOn() ? was.current : null);
  useEffect(() => (open ? undefined : was.current ? back() : undefined), [open]);
  return (e) => (e.preventDefault(), back());
}

/** Who has just finished: their tick draws itself. Forgotten after a second, or folding the sidebar would draw it again. */
/** Which sessions finished since you last looked at them, also while this window was closed. */
export function useUnseen(data: Sessions | null, selected: string | null): (r: Row) => boolean {
  const seen = useRef<Record<string, number>>(null!);
  seen.current ??= JSON.parse(localStorage.getItem("seen-sessions") ?? "{}") as Record<string, number>;
  useEffect(() => {
    if (!data || data.error) return;
    const old = JSON.stringify(seen.current);
    // One you see for the first time is not news; one that has left the list is forgotten.
    seen.current = Object.fromEntries(data.rows.map((r) => [r.name, r.name === selected ? r.since_ms ?? 0 : seen.current[r.name] ?? r.since_ms ?? 0]));
    const now = JSON.stringify(seen.current);
    if (now !== old) localStorage.setItem("seen-sessions", now);
  }, [data, selected]);
  // Its answer is what is new: a session that only started, or that you stopped, has none.
  return (r) => r.name !== selected && r.status === "idle" && !!r.note && (r.since_ms ?? 0) > (seen.current[r.name] ?? Infinity);
}

/** The key for something, shown after it was done the slow way three times; twice at most, and never once the key was used. */
export function useKeyHints(): { slow: (id: string) => boolean; fast: (id: string) => void } {
  return useMemo(() => {
    const all = JSON.parse(localStorage.getItem("key-hints") ?? "{}") as Record<string, { slow: number; shown: number; known?: boolean }>;
    const of = (id: string) => (all[id] ??= { slow: 0, shown: 0 });
    const save = () => localStorage.setItem("key-hints", JSON.stringify(all));
    return {
      slow: (id) => {
        const h = of(id);
        if (h.known || h.shown >= 2) return false;
        const now = ++h.slow % 3 === 0;
        if (now) h.shown++;
        return save(), now;
      },
      fast: (id) => ((of(id).known = true), save()),
    };
  }, []);
}

export function useFinished(data: Sessions | null): (r: Row) => boolean {
  const [seen, see] = useState<{ data: Sessions | null; was: Map<string, Status>; at: Map<string, number> }>({ data: null, was: new Map(), at: new Map() });
  if (data && data !== seen.data) {
    const now = performance.now(), at = new Map([...seen.at].filter(([, t]) => now - t < 1000));
    for (const r of data.rows) if (r.status !== "idle") at.delete(r.name); else if (seen.was.get(r.name) === "working") at.set(r.name, now);
    see({ data, was: new Map(data.rows.map((r) => [r.name, r.status])), at });
  }
  return (r) => seen.at.has(r.name);
}
