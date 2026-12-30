import { ArrowDown01Icon, ArrowUp01Icon, Cancel01Icon } from "@hugeicons/core-free-icons";
import { useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef, useState, type RefObject } from "react";
import { places, pressed, readable, type Block } from "./logic";
import { IconButton } from "./ui";
import { t } from "./words";

/** The `nth` place in a message where `typed` stands. */
export interface Hit { typed: string; nth: number }

const PART = "p, li, td, th, h1, h2, h3, h4, pre, blockquote, .each";
/** The places on the page, also across a word that is bold or a link. */
export function ranges(el: Element, typed: string): Range[] {
  const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  const nodes: { node: Node; from: number }[] = [];
  let all = "", part: Element | null = null;
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const p = n.parentElement!;
    if (!p.closest(".prose, .each") || p.closest("button.copy")) continue;
    const now = p.closest(PART);
    if (now !== part) (all += "\n"), (part = now);
    nodes.push({ node: n, from: all.length });
    all += n.textContent;
  }
  const at = (i: number) => nodes.findLast((n) => n.from <= i) ?? nodes[0]!;
  return places(all, typed).map(([a, b]) => {
    const r = document.createRange(), one = at(a), two = at(b - 1);
    r.setStart(one.node, Math.min(a - one.from, one.node.textContent!.length));
    r.setEnd(two.node, Math.min(b - two.from, two.node.textContent!.length));
    return r;
  });
}

const said = (b: Block) => (b.kind === "item" && b.item.kind === "you" ? b.item.text : b.kind === "item" && b.item.kind === "reply" ? readable(b.item.text) : "");

interface Props { list: Block[]; drawn: number; box: RefObject<HTMLDivElement | null>; inner: RefObject<HTMLDivElement | null>; earlier: boolean; onGo: (to: { key: string; hit: Hit }) => void }

/** Ctrl+F: in what you and it said, also in what isn't drawn. */
export function Find({ list, drawn, box, inner, earlier, onGo }: Props) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const typed = useDeferredValue(open ? text.trim() : "");
  const [on, setOn] = useState(0);
  const field = useRef<HTMLInputElement>(null);
  /** You were writing: closed, the keys go on there. In the conversation the next digit would answer a question. */
  const from = useRef<HTMLElement | null>(null);
  const hits = useMemo(() => (typed ? list.flatMap((b) => places(said(b), typed).map((_, nth) => ({ key: b.key, nth }))) : []), [list, typed]);
  const now = hits[Math.min(on, hits.length - 1)];

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.metaKey || e.shiftKey || pressed(e).toLowerCase() !== "f" || (e.target as Element).closest?.(".xterm")) return;
      e.preventDefault(); // the browser's own finds only what is drawn
      if (document.querySelector("[role=dialog]") || box.current?.closest("[inert]")) return;
      const at = document.activeElement;
      if (at !== field.current) from.current = at?.matches(".composer textarea") ? (at as HTMLElement) : null;
      setOpen(true);
      field.current?.select();
      field.current?.focus();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [box]);

  const go = (i: number) => {
    if (!hits.length) return;
    const n = (i + hits.length) % hits.length;
    setOn(n);
    onGo({ key: hits[n]!.key, hit: { typed, nth: hits[n]!.nth } });
  };
  // Other words: the first from where you are on, else the last one.
  useLayoutEffect(() => {
    if (!hits.length || !box.current) return;
    const edge = box.current.getBoundingClientRect().top;
    const here = [...inner.current!.querySelectorAll<HTMLElement>(":scope > .turn")].find((x) => x.getBoundingClientRect().bottom > edge)?.dataset.key;
    const from = list.findIndex((b) => b.key === here);
    const order = new Map(list.map((b, i) => [b.key, i]));
    const i = hits.findIndex((h) => order.get(h.key)! >= from);
    go(i < 0 ? hits.length - 1 : i);
  }, [typed]);

  useEffect(() => {
    if (!CSS.highlights) return;
    const all: Range[] = [];
    let one: Range | undefined;
    for (const key of new Set(hits.map((h) => h.key))) {
      const el = inner.current?.querySelector(`:scope > [data-key="${key}"]`);
      const r = el ? ranges(el, typed) : [];
      if (now?.key === key) one = r[Math.min(now.nth, r.length - 1)];
      all.push(...r);
    }
    if (all.length) CSS.highlights.set("find", new Highlight(...all));
    if (one) {
      const h = new Highlight(one);
      h.priority = 1;
      CSS.highlights.set("find-now", h);
    }
    return () => void (CSS.highlights.delete("find"), CSS.highlights.delete("find-now"));
  }, [hits, now, drawn, typed]);

  if (!open) return null;
  const clear = () => void (CSS.highlights?.delete("find"), CSS.highlights?.delete("find-now"));
  const close = () => (setOpen(false), clear(), (from.current?.isConnected ? from.current : box.current)?.focus({ preventScroll: true }));
  return (
    <div role="search" className="find-here" onKeyDown={(e) => {
      if (e.key === "Escape") (e.stopPropagation(), close());
      else if (e.key === "Enter" && e.target === field.current && !e.nativeEvent.isComposing) (e.preventDefault(), go(on + (e.shiftKey ? -1 : 1)));
    }}>
      <div>
        <input ref={field} autoFocus dir="auto" aria-label={t.findHere} placeholder={t.findHere} value={text} onChange={(e) => setText(e.target.value)} />
        <small role="status">{typed && (hits.length ? t.findAt(Math.min(on, hits.length - 1) + 1, hits.length) : t.findNone)}</small>
        <IconButton label={t.keyed(t.findBefore, "Shift+Enter")} i={ArrowUp01Icon} disabled={!hits.length} onClick={() => go(on - 1)} />
        <IconButton label={t.keyed(t.findNext, "Enter")} i={ArrowDown01Icon} disabled={!hits.length} onClick={() => go(on + 1)} />
        <IconButton label={t.close} i={Cancel01Icon} onClick={close} />
      </div>
      {earlier && <small>{t.findNotEarlier}</small>}
    </div>
  );
}
