import { lively } from "./verbs";
import { ArrowRight01Icon, ArrowUp01Icon, BotIcon, FileEditIcon, TerminalIcon, Tick02Icon, WorkflowCircle03Icon } from "@hugeicons/core-free-icons";
import type { IconSvgElement } from "@hugeicons/react";
import { useMemo, useRef, useState, type ReactNode } from "react";
import { baseName, fileKind, shortPath, since, type Change, unmarked } from "./logic";
import { Glide, Opens, useCalm } from "./motion";
import { FILE_ICON, type View } from "./side";
import type { Flow, Helper, Item, Job, Output, Row, Which, Work } from "./types";
import { cn, Icon } from "./ui";
import { t } from "./words";

/** What runs under a session: its subagents, its workflows and the commands it left running. It shows in three places: beside
 *  the chat when there is room (Overview), else as a line above the message box (Strip), and under the session in the sidebar. */

export type Open = (which: Which) => void;
export const ICON = { helper: BotIcon, flow: WorkflowCircle03Icon, job: TerminalIcon } satisfies Record<Which["what"], IconSvgElement>;

const on = (x: { ended: number | null }) => x.ended === null;
export const running = (w: Work): Work => ({ helpers: w.helpers.filter(on), flows: w.flows.filter(on), jobs: w.jobs.filter(on) });
export const count = (w: Work) => w.helpers.length + w.flows.length + w.jobs.length;

/** How far a workflow is, in agents that are done and in phases. It knows only the agents that were started: how many come later isn't known. */
export function size(f: Flow): { done: number; all: number; phase: number; phases: number } {
  const all = f.phases.flatMap((p) => p.helpers);
  const at = f.phases.findLastIndex((p) => p.state !== "next");
  return { done: all.filter((h) => !on(h)).length, all: all.length, phase: at + 1, phases: f.phases.length };
}

/** "2 subagents · 1 workflow, 33 of 48 agents done · 3 commands" */
export function said(w: Work): { icon: IconSvgElement; text: string }[] {
  const parts: { icon: IconSvgElement; text: string }[] = [];
  if (w.helpers.length) parts.push({ icon: ICON.helper, text: t.subagents(w.helpers.length) });
  const sizes = w.flows.map(size), sum = (k: "done" | "all") => sizes.reduce((n, s) => n + s[k], 0);
  if (w.flows.length) parts.push({ icon: ICON.flow, text: t.workflows(w.flows.length, sum("done"), sum("all")) });
  if (w.jobs.length) parts.push({ icon: ICON.job, text: t.background(w.jobs.length) });
  return parts;
}

const Said = ({ work }: { work: Work }) => <>{said(work).map((p) => <span key={p.text} className="count"><Icon i={p.icon} size={16} />{p.text}</span>)}</>;

/** One bar for each phase, as long as it has agents, so that all of it is as full as "33 of 48" says. */
export function Phases({ flow }: { flow: Flow }) {
  return (
    <span className="phases" aria-hidden>
      {flow.phases.map((p, i) => <i key={i} data-state={p.state} style={{ flexGrow: Math.max(1, p.helpers.length) }}><b style={{ width: `${p.helpers.length ? Math.round((100 * p.helpers.filter((h) => !on(h)).length) / p.helpers.length) : p.state === "done" ? 100 : 0}%` }} /></i>)}
    </span>
  );
}

/** When it runs: for how long. When it has ended: how long ago. */
const Time = ({ x, now }: { x: { started: number; ended: number | null }; now: number }) => <time>{on(x) ? since(x.started, now) : t.ended_(since(x.ended, now))}</time>;

interface LineProps { icon: IconSvgElement; title: string; under?: ReactNode; x: { started: number; ended: number | null }; now: number; code?: boolean; bad?: boolean; onOpen?: () => void; children?: ReactNode }
export function Line({ icon, title, under, x, now, code, bad, onOpen, children }: LineProps) {
  return (
    <button type="button" className="run" data-ended={!on(x) || undefined} disabled={!onOpen} onClick={onOpen}>
      <span className="run-icon" data-bad={bad || undefined}><Icon i={on(x) || bad ? icon : Tick02Icon} size={18} /></span>
      <span className="min-w-0 flex-1">
        <span className="flex items-baseline gap-2"><span className={cn("cut flex-1", code && "code")} dir={code ? "ltr" : "auto"}>{title}</span><Time x={x} now={now} /></span>
        {children}
        {under && <small className="cut block" dir="auto">{under}</small>}
      </span>
    </button>
  );
}

export const HelperLine = ({ h, now, onOpen }: { h: Helper; now: number; onOpen: Open }) => (
  <Line icon={ICON.helper} title={h.desc} under={on(h) ? lively(h.activity, h.id ?? h.desc, h.started, now ?? Date.now()) : t.took(since(h.started, h.ended!))} x={h} now={now} onOpen={h.id ? () => onOpen({ what: "helper", id: h.id! }) : undefined} />
);
const FlowLine = ({ f, now, onOpen }: { f: Flow; now: number; onOpen: Open }) => {
  const s = size(f), at = f.phases[s.phase - 1];
  return (
    <Line icon={ICON.flow} title={f.name} under={on(f) ? t.flowAt(s, at?.title ?? "") : t.outcome(f.outcome, s.all)} bad={f.outcome === "failed"} x={f} now={now} onOpen={() => onOpen({ what: "flow", id: f.id })}>
      {on(f) && <Phases flow={f} />}
    </Line>
  );
};
const JobLine = ({ j, now, onOpen }: { j: Job; now: number; onOpen: Open }) => (
  <Line icon={ICON.job} title={j.what || j.command} code={!j.what} under={j.what ? <span className="code" dir="ltr">{j.command}</span> : j.by && t.startedBy(j.by)} x={j} now={now} onOpen={() => onOpen({ what: "job", id: j.id })} />
);

/** Everything that runs; what has ended is folded away under it. */
function Runs({ work, now, onOpen }: { work: Work; now: number; onOpen: Open }) {
  const [all, setAll] = useState(false);
  const lines = (w: Work) => <>
    {w.flows.map((f) => <li key={f.id} data-glide={f.id}><FlowLine f={f} now={now} onOpen={onOpen} /></li>)}
    {w.helpers.map((h, i) => <li key={h.id ?? `h${i}`} data-glide={h.id ?? `h${i}`}><HelperLine h={h} now={now} onOpen={onOpen} /></li>)}
    {w.jobs.map((j) => <li key={j.id} data-glide={j.id}><JobLine j={j} now={now} onOpen={onOpen} /></li>)}
  </>;
  const live = running(work);
  const over: Work = { helpers: work.helpers.filter((x) => !on(x)), flows: work.flows.filter((x) => !on(x)), jobs: work.jobs.filter((x) => !on(x)) };
  return (
    <Glide order={[...live.flows, ...live.helpers, ...live.jobs].map((x) => x.id).join() + !count(over)}>
      {count(live) > 0 && <ul className="runs">{lines(live)}</ul>}
      {count(over) > 0 && <button type="button" aria-expanded={all} className="fold" data-glide="over" onClick={() => setAll(!all)}><Icon i={ArrowRight01Icon} size={16} /><small>{t.justFinished(count(over), over.flows.filter((f) => f.outcome === "failed").length)}</small></button>}
      <Opens>{all && count(over) > 0 && <ul className="runs">{lines(over)}</ul>}</Opens>
    </Glide>
  );
}

/** Above the message box, while something runs and there is no room beside the chat. */
export function Strip({ row, show, now, onOpen }: { row: Row; show: boolean; now: number; onOpen: Open }) {
  const [open, setOpen] = useState(false);
  const live = running(row.work);
  const some = count(live) > 0;
  return (
    <Opens>{show && (some || (open && count(row.work) > 0)) && (
      <section className="running" aria-label={t.runningUnder(row.name)}>
        <Opens>{open && <div className="running-list scroller"><Runs work={row.work} now={now} onOpen={onOpen} /></div>}</Opens>
        <button type="button" className="running-line" aria-expanded={open} aria-label={`${said(live).map((p) => p.text).join(", ") || t.nothingRuns}. ${open ? t.hideRunning : t.showRunning}`} onClick={() => setOpen(!open)}>
          <span className="counts">{some ? <Said work={live} /> : t.nothingRuns}</span>
          <Icon i={ArrowUp01Icon} size={18} />
        </button>
      </section>
    )}</Opens>
  );
}

const FEW = 6;
/** A part of the overview, with its first few things and a way to all of them. */
function Part<T>({ title, more, list, onAll, children }: { title: string; more?: ReactNode; list: T[]; onAll?: () => void; children: (x: T, i: number) => ReactNode }) {
  const [all, setAll] = useState(false);
  if (!list.length) return null;
  return (
    <section>
      <header><h2>{title}</h2>{more}</header>
      <ul>{(all ? list : list.slice(0, FEW)).map(children)}</ul>
      {list.length > FEW && !(all && onAll) && <button type="button" className="link ms-2.5 mt-1" onClick={onAll ?? (() => setAll(!all))}><small>{all ? t.showFewer : t.showAllN(list.length)}</small></button>}
    </section>
  );
}

/** Beside the chat, on the same ground: what runs, what changed, and what you asked, to go back to it. */
export function Overview({ row, now, items, made, changes, onOpen, onShow, onJump }: { row: Row; now: number; items: Item[]; made: Output[]; changes: Change[]; onOpen: Open; onShow: (v: View) => void; onJump: (item: number) => void }) {
  const box = useRef<HTMLElement>(null);
  useCalm(box);
  const live = running(row.work);
  const yours = useMemo(() => items.flatMap((x, i) => (x.kind === "you" && !x.from ? [{ i, text: x.text.replace(/^(\s*\[Image #\d+\])+/, "").trim().split("\n")[0] || x.text.trim() }] : [])).reverse(), [items]);
  const add = changes.reduce((n, c) => n + c.add, 0), del = changes.reduce((n, c) => n + c.del, 0);
  return (
    <aside ref={box} className="pane overview scroller" aria-label={t.overview}>
      <section>
        <header><h2>{t.runningNow}</h2></header>
        <small className="block px-2.5 pb-1">{t.runs(live) || t.nothingRunsText}</small>
        <Runs work={row.work} now={now} onOpen={onOpen} />
      </section>
      <Part title={t.artifacts} list={made}>{(o) => (
        <li key={o.path}><button type="button" className="run" title={shortPath(o.path)} onClick={() => onShow(o)}><span className="run-icon"><Icon i={FILE_ICON[fileKind(o.path)]} size={18} /></span><span className="cut flex-1" dir="auto">{o.title}</span></button></li>
      )}</Part>
      <Part title={t.changedFiles} more={<small className="tabular-nums" dir="ltr">+{add} −{del}</small>} list={changes} onAll={() => onShow("changes")}>{(c) => (
        <li key={c.path}><button type="button" className="run" title={shortPath(c.path)} onClick={() => onShow({ path: c.path, title: baseName(c.path), url: null, made: false })}>
          <span className="run-icon"><Icon i={FileEditIcon} size={18} /></span><span className="cut flex-1" dir="ltr">{baseName(c.path)}</span><small className="tabular-nums" dir="ltr">+{c.add} −{c.del}</small>
        </button></li>
      )}</Part>
      <Part title={t.youAsked} list={yours}>{(y) => <li key={y.i}><button type="button" className="run asked" onClick={() => onJump(y.i)} aria-label={t.goTo(y.text)}><span dir="auto">{unmarked(y.text)}</span></button></li>}</Part>
    </aside>
  );
}
