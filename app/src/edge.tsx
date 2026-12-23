import { useEffect, useRef, useState } from "react";
import { zoom } from "./motion";
import { t } from "./words";

/** How wide the list of sessions is: null, as it comes. */
export function useListWidth(): [number | null, (w: number | null) => void] {
  const [w, set] = useState<number | null>(() => Number(localStorage.getItem("list-width")) || null);
  useEffect(() => {
    if (w) document.documentElement.style.setProperty("--list", `${w}px`), localStorage.setItem("list-width", String(w));
    else document.documentElement.style.removeProperty("--list"), localStorage.removeItem("list-width");
  }, [w]);
  return [w, set];
}

const LEAST = 220, MOST = 520, STEP = 16;
const within = (w: number) => Math.round(Math.min(MOST, Math.max(LEAST, w)));

/** The edge between the list of sessions and the chat: drag it, or use the arrows. A double click puts it back. */
export function Edge({ onWidth }: { onWidth: (w: number | null) => void }) {
  const me = useRef<HTMLDivElement>(null);
  const from = useRef<{ x: number; w: number; to: number } | null>(null);
  const [holding, hold] = useState(false);
  const list = () => me.current!.previousElementSibling as HTMLElement;
  const way = () => (getComputedStyle(me.current!).direction === "rtl" ? -1 : 1);
  // What a small window leaves of it (styles.css) is where the next drag starts.
  const end = () => {
    const f = from.current;
    from.current = null;
    hold(false);
    if (f && f.to !== f.w) onWidth(f.to);
  };
  return (
    <div
      ref={me} className="edge" role="separator" tabIndex={0} aria-orientation="vertical" aria-label={t.listEdge} aria-valuemin={LEAST} aria-valuemax={MOST} title={t.listEdgeHow} data-holding={holding || undefined}
      onDoubleClick={() => onWidth(null)}
      onPointerDown={(e) => {
        if (e.button) return;
        const w = Math.round(list().getBoundingClientRect().width / zoom());
        from.current = { x: e.clientX, w, to: w };
        e.currentTarget.setPointerCapture(e.pointerId);
        hold(true);
      }}
      onPointerMove={(e) => {
        const f = from.current;
        if (!f || e.clientX === f.x) return;
        f.to = within(f.w + ((e.clientX - f.x) / zoom()) * way());
        document.documentElement.style.setProperty("--list", `${f.to}px`);
      }}
      onPointerUp={end} onLostPointerCapture={end}
      onKeyDown={(e) => {
        const step = e.key === "ArrowRight" ? STEP : e.key === "ArrowLeft" ? -STEP : 0;
        if (!step || e.ctrlKey || e.altKey) return;
        e.preventDefault();
        onWidth(within(list().getBoundingClientRect().width / zoom() + step * way()));
      }}
    />
  );
}
