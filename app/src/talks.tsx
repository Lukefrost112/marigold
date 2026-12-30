import { ArrowDown01Icon, BubbleChatIcon, Cancel01Icon } from "@hugeicons/core-free-icons";
import { DropdownMenu } from "radix-ui";
import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { bridge } from "./bridge";
import { GroupBox, notYet, StopAll, useGoing } from "./group";
import { grouped, initials, inGroup, since } from "./logic";
import { Markdown } from "./markdown";
import { Face } from "./projects";
import type { Row, Talk } from "./types";
import { Button, cn, Icon, IconButton, Tip } from "./ui";
import { t } from "./words";

/** What the sessions said to each other, the newest last. Only the size of its files is looked at until something is new. */
export function useTalks(): Talk[] {
  const [all, set] = useState<Talk[]>([]);
  useEffect(() => {
    let live = true, timer = 0, have: string | null = null;
    const look = async () => {
      const now = await bridge.talks(have).catch(() => null);
      if (!live) return;
      if (now) (have = now[0]), set(now[1]);
      timer = window.setTimeout(look, document.hidden ? 15_000 : 2500);
    };
    void look();
    return () => ((live = false), clearTimeout(timer));
  }, []);
  return all;
}

/** Above the sessions: the last thing that was said. */
export function TalksRow({ last, on, folded, now, onOpen }: { last: Talk | undefined; on: boolean; folded: boolean; now: number; onOpen: () => void }) {
  const you = last?.you?.to;
  const line = !last ? t.talksAbout : `${last.you?.stop ? t.you : you ? t.youTo(you.length === 1 ? you[0]!.name : t.nSessions(you.length)) : t.toWhom(last.from, last.to)}: ${last.text.replace(/\s+/g, " ").slice(0, 120)}`;
  const b = (
    <button type="button" className="row talks-row" aria-current={on || undefined} aria-label={`${t.talks}. ${line}`} onClick={onOpen}>
      <span className="face" aria-hidden><Icon i={BubbleChatIcon} size={18} /></span>
      {!folded && <span className="words"><span className="name cut">{t.talks}</span><small><span className="cut flex-1" dir="auto">{line}</span>{last && <time>{since(last.at, now)}</time>}</small></span>}
    </button>
  );
  return <div className="talks-at">{folded ? <Tip side="end" text={<>{t.talks}<br />{line}</>}>{b}</Tip> : b}</div>;
}

/** So many are drawn at first, and so many more each time. */
const STEP = 80;
/** A longer one shows its beginning. */
const long = (text: string) => text.length > 900 || text.split("\n").length > 14;

/** The messages between the sessions as one group chat. */
export function Talks({ all: log, rows, onSession, onClose }: { all: Talk[]; rows: Row[]; onSession: (name: string) => void; onClose: () => void }) {
  const [who, setWho] = useState<string | null>(null);
  const [most, setMost] = useState(STEP);
  const going = useGoing();
  const all = useMemo(() => [...log, ...notYet(log, going)], [log, going]);
  const mine = useMemo(() => (who === null ? all : all.filter((m) => m.from === who || m.to === who || m.you?.to.some((g) => g.name === who))), [all, who]);
  const days = useMemo(() => grouped(mine.slice(-most)), [mine, most]);
  // Those who said or heard something, the latest first.
  const names = useMemo(() => [...new Set(all.toReversed().flatMap((m) => (m.you ? [] : [m.from, m.to])))], [all]);
  const row = (name: string) => rows.find((r) => r.name === name);

  const box = useRef<HTMLDivElement>(null);
  const end = useRef(true);
  const [behind, setBehind] = useState(false);
  const down = () => void (box.current!.scrollTop = box.current!.scrollHeight);
  // Two can come in the same millisecond, and at the most that is read their number stays.
  const last = `${mine.length} ${mine.at(-1)?.at} ${mine.at(-1)?.text} ${mine.at(-1)?.you?.to.map((g) => g.how).join("")}`;
  // At the end it stays there; further up what you read stays where it is, and a button says that there is more.
  useLayoutEffect(() => (end.current ? down() : setBehind(true)), [last]);
  useLayoutEffect(() => ((end.current = true), setBehind(false), setMost(STEP), down()), [who]);
  // The box below grows with what you write, and the window changes: the end stays in sight.
  useEffect(() => {
    const o = new ResizeObserver(() => box.current && end.current && down());
    o.observe(box.current!);
    return () => o.disconnect();
  }, []);
  const height = useRef(0);
  const earlier = () => ((height.current = box.current!.scrollHeight), setMost((n) => n + STEP));
  useLayoutEffect(() => {
    if (height.current) box.current!.scrollTop += box.current!.scrollHeight - height.current;
    height.current = 0;
  }, [most]);

  const mention = (name: string) => {
    const r = row(name);
    return r ? <button type="button" className="at" data-tag={r.color ?? undefined} title={t.goToSession(name)} onClick={() => onSession(name)}><bdi>@{name}</bdi></button> : <span className="at"><bdi>@{name}</bdi></span>;
  };
  return (
    <section className="pane group-chat h-full" aria-label={t.talks} onKeyDown={(e) => e.key === "Escape" && e.currentTarget.contains(e.target as Node) && onClose()}>
      <header className="head">
        <div>
          <h1 className="cut">{t.talks}</h1>
          <small className="cut">{t.talksAbout}</small>
        </div>
        {inGroup(rows).length > 0 && <StopAll rows={rows} />}
        <DropdownMenu.Root>
          <DropdownMenu.Trigger className="pick whose" aria-label={t.talksOf(who)}><span className="cut" dir="auto">{who ?? t.everyone}</span><Icon i={ArrowDown01Icon} size={16} /></DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content align="end" sideOffset={4} className="menu grows scroller z-50 max-h-[min(420px,var(--radix-dropdown-menu-content-available-height))] w-64 overflow-y-auto">
              {[null, ...names].map((n) => <DropdownMenu.Item key={n ?? ""} className={cn("menu-item", n === who && "font-semibold")} onSelect={() => setWho(n)}><span className="cut" dir="auto">{n ?? t.everyone}</span></DropdownMenu.Item>)}
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>
        <IconButton label={t.close} i={Cancel01Icon} onClick={onClose} />
      </header>
      <div className="relative min-h-0 flex-1">
        <div ref={box} role="log" aria-label={t.talks} tabIndex={0} className="scroller talks" onScroll={(e) => {
          const b = e.currentTarget;
          end.current = b.scrollHeight - b.scrollTop - b.clientHeight < 40;
          if (end.current) setBehind(false);
        }}>
          {mine.length > most && <Button className="soft mx-auto" onClick={earlier}>{t.earlierTalks}</Button>}
          {!all.length && <p className="talks-none">{t.talksNone}</p>}
          {days.map((d) => (
            <section key={d.day} aria-label={t.day(d.at)}>
              <h2 className="talks-day">{t.day(d.at)}</h2>
              {d.runs.map((run) => {
                const you = run.all[0]!.you;
                if (you) return <Yours key={`${run.at} you`} m={run.all[0]!} at={mention} all={you.to.length > 1 && inGroup(rows).every((r) => you.to.some((g) => g.name === r.name))} />;
                const r = row(run.from);
                return (
                  <article key={`${run.at} ${run.from} ${run.to}`} className="talk-by" aria-label={t.talkOf(run.from)}>
                    {r ? <Face row={r} /> : <span className="face" aria-hidden>{initials(run.from)}</span>}
                    <div className="min-w-0 flex-1">
                      <header>{r ? <button type="button" className="who cut" dir="auto" title={t.goToSession(run.from)} onClick={() => onSession(run.from)}>{run.from}</button> : <b className="who cut" dir="auto">{run.from}</b>}<span className="for">{t.toOnly} {mention(run.to)}</span><time dateTime={new Date(run.at).toISOString()}>{t.clock(run.at)}</time></header>
                      {run.all.map((m, i) => <Said key={`${m.at} ${i}`} m={m} />)}
                    </div>
                  </article>
                );
              })}
            </section>
          ))}
        </div>
        {behind && <Button className="soft talks-new" onClick={() => (down(), setBehind(false))}><Icon i={ArrowDown01Icon} size={16} />{t.newTalks}</Button>}
      </div>
      {inGroup(rows).length > 0 && <GroupBox rows={rows} first={row(who ?? "") ? who : null} />}
    </section>
  );
}

/** One of yours, on your side. Whom it was for stands over it, and under it only what isn't as you would expect. */
function Yours({ m, at, all }: { m: Talk & { going?: boolean }; all: boolean; at: (name: string) => React.ReactNode }) {
  const { to, stop } = m.you!;
  return (
    <article className="talk-you" aria-label={t.you}>
      <header>{!stop && <span className="for">{t.toOnly} {all ? t.toAll : to.length > 4 ? t.nSessions(to.length) : to.map((g, i) => <Fragment key={g.name}>{i > 0 && ", "}{at(g.name)}</Fragment>)}</span>}<time dateTime={new Date(m.at).toISOString()}>{t.clock(m.at)}</time></header>
      <div className="you" data-stop={stop || undefined} data-going={m.going || undefined}><Markdown text={m.text} /></div>
      {!m.going && t.became(to, stop).map((l) => <small key={l}>{l}</small>)}
    </article>
  );
}

function Said({ m }: { m: Talk }) {
  const [open, setOpen] = useState(false);
  const more = long(m.text);
  const state = m.state === "arrived" ? null : t.fates[m.state];
  return (
    <div className="talk-said" data-state={m.state}>
      <div className={cn("talk-text", more && !open && "short")} title={m.cut ? t.talkCut : undefined}><Markdown text={m.text + (m.cut ? "…" : "")} /></div>
      {(more || state) && <small className="flex flex-wrap gap-x-3">{more && <button type="button" className="link" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? t.lessText : t.allText}</button>}{state && <span>{state}</span>}</small>}
    </div>
  );
}
