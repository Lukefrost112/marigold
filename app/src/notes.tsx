import { Alert02Icon, Cancel01Icon, HelpCircleIcon, Tick02Icon } from "@hugeicons/core-free-icons";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useSessions } from "./app";
import { bridge, type Note } from "./bridge";
import { needs } from "./logic";
import { Face } from "./projects";
import { rereadPrefs } from "./settings";
import { Icon, IconButton } from "./ui";
import { t } from "./words";

const KINDS = { needs: { i: HelpCircleIcon, says: t.noteNeeds }, stopped: { i: Alert02Icon, says: t.noteStopped }, finished: { i: Tick02Icon, says: t.noteFinished } };
/** How long one stays, in ms. What waits for you stays longer; under the pointer nothing goes. */
const STAYS = { needs: 14_000, stopped: 14_000, finished: 7_000 };
const MOST = 3;

/** Marigold's own notifications, in a small window of their own at the corner of the screen. One card for each session: what is new in it
 *  takes the place of what was there. It never takes the keyboard. */
export function Notes() {
  const data = useSessions();
  const [all, setAll] = useState<(Note & { left: number })[]>([]);
  const over = useRef(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const take = () => void bridge.notes().then((news) => news.length && setAll((old) => [...news.map((n) => ({ ...n, left: STAYS[n.kind] })), ...old.filter((o) => !news.some((n) => n.name === o.name))]));
    const theme = (e: StorageEvent) => rereadPrefs(e.key);
    window.addEventListener("storage", theme);
    const off = bridge.onNote(take);
    take();
    return () => (off(), window.removeEventListener("storage", theme));
  }, []);
  const any = all.length > 0;
  useEffect(() => {
    if (!any) return;
    const tick = setInterval(() => !over.current && setAll((old) => old.map((n) => ({ ...n, left: n.left - 500 })).filter((n) => n.left > 0)), 500);
    return () => clearInterval(tick);
  }, [any]);
  // Answered meanwhile, in Marigold or in a terminal: there is nothing to say any more.
  const rows = data?.rows;
  useEffect(() => {
    if (rows) setAll((old) => (old.some((n) => gone(n)) ? old.filter((n) => !gone(n)) : old));
    function gone(n: Note) {
      const r = rows!.find((r) => r.name === n.name);
      return !r || (n.kind === "needs" && !needs(r));
    }
  }, [rows]);
  const shown = all.slice(0, MOST), more = all.length - shown.length;
  useLayoutEffect(() => {
    if (!any) over.current = false; // it went away under the pointer
    let last = 0;
    const say = () => { const h = any ? box.current!.getBoundingClientRect().height : 0; if (h !== last || !any) void bridge.noteSize((last = h)); };
    say();
    // The same words can need more lines later: the face comes with the list of sessions, and the window gets its width on its screen.
    const ro = any ? new ResizeObserver(say) : null;
    ro?.observe(box.current!);
    return () => ro?.disconnect();
  }, [any, shown.map((n) => n.name + n.text).join("\n"), more > 0]);
  const close = (name: string) => setAll((old) => old.filter((n) => n.name !== name));
  return (
    <div ref={box} className="notes" role="log" aria-label={t.notifications} onPointerEnter={() => (over.current = true)} onPointerLeave={() => (over.current = false)}>
      {shown.map((n) => {
        const row = rows?.find((r) => r.name === n.name), k = KINDS[n.kind];
        return (
          <div key={n.name} className="note" data-kind={n.kind}>
            <button type="button" className="note-go" onClick={() => (close(n.name), void bridge.noteOpen(n.name))}>
              {row && <Face row={row} />}
              <span className="min-w-0 flex-1">
                <span className="note-head"><b className="cut" dir="auto">{n.name}</b><span className="note-says">{k.says}</span><Icon i={k.i} size={16} /></span>
                {n.text && <span className="note-text" dir="auto">{n.text}</span>}
              </span>
            </button>
            <IconButton label={t.close} i={Cancel01Icon} onClick={() => close(n.name)} />
          </div>
        );
      })}
      {more > 0 && <small className="note-more">{t.noteMore(more)}</small>}
    </div>
  );
}
