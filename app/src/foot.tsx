import { Clock01Icon, Settings02Icon } from "@hugeicons/core-free-icons";
import { UpdateLine, usePrefs } from "./settings";
import { HereLine } from "./share";
import { useEffect, useState } from "react";
import { bridge } from "./bridge";
import { t } from "./words";
import { since } from "./logic";
import { Opens } from "./motion";
import type { Heavy, Limits, Plan } from "./types";
import { Dots, Icon, IconButton } from "./ui";

/** The bottom of the sidebar: how much of the week each agent here has used, and Settings. */
export function Foot({ heavy, now, onSession, onSettings }: { heavy?: Heavy[]; now: number; onSession: (name: string) => void; onSettings: (page?: "remote") => void }) {
  const p = usePrefs();
  return (
    <footer className="foot">
      <HereLine onLook={() => onSettings("remote")} />
      <UpdateLine />
      <Opens>{!!heavy?.length && <HeavyJobs all={heavy} now={now} onSession={onSession} />}</Opens>
      {p.limits && <LimitsLines />}
      <IconButton className="foot-settings" label={t.keyed(t.settings, "Ctrl+,")} i={Settings02Icon} size={18} onClick={() => onSettings()} />
    </footer>
  );
}

/** So many are shown; of the ones that wait further back only how many. */
const MOST = 4;

/** Builds and test runs that the sessions share a few places for: which run, who waits for a place, and since when. */
function HeavyJobs({ all, now, onSession }: { all: Heavy[]; now: number; onSession: (name: string) => void }) {
  return (
    <section className="heavy" aria-label={t.heavy}>
      <h3>{t.heavy}</h3>
      <ul>
        {all.slice(0, MOST).map((h) => {
          const time = since(h.since_ms, now), words = <><span className="heavy-state">{h.waits ? <Icon i={Clock01Icon} size={14} /> : <Dots />}</span><b className="cut" dir="auto">{h.session ?? t.heavyNobody}</b><span className="cut flex-1" dir="auto">{h.what}</span><time>{time}</time></>;
          const title = t.heavyTip(h.waits, h.command, h.mb), label = t.heavySaid(h.session ?? t.heavyNobody, h.what, h.waits, time);
          return <li key={h.pid}>{h.session ? <button type="button" title={title} aria-label={label} onClick={() => onSession(h.session!)}>{words}</button> : <span title={title}>{words}</span>}</li>;
        })}
      </ul>
      {all.length > MOST && <small>{t.heavyMore(all.length - MOST)}</small>}
    </section>
  );
}

function useLimits(): Limits | null {
  const [l, set] = useState<Limits | null>(null);
  useEffect(() => {
    const off = bridge.onLimits(set);
    void bridge.limits().then(set);
    return off;
  }, []);
  return l;
}

/** One bar for each agent that says its numbers. */
export function LimitsLines() {
  const l = useLimits();
  if (!l || (!l.claude && !l.gemini && !l.chatgpt)) return null;
  const c = l.claude;
  return (
    <div className="limits">
      {c && <Bar name={t.weekOf(t.agents.claude)} percent={c.percent} resets={c.resets} level={c.level} line={c.line} over={c.over} />}
      {(["gemini", "chatgpt"] as const).map((a) => l[a] && <PlanBar key={a} name={t.agents[a]} plan={l[a]} />)}
    </div>
  );
}

function PlanBar({ name, plan }: { name: string; plan: Plan }) {
  const main = plan.week ?? plan.five_hour;
  return main && <Bar name={(plan.week ? t.weekOf : t.fiveHoursOf)(name)} percent={main.percent} resets={main.resets} level={plan.level} also={plan.week && plan.five_hour ? t.fiveHour(plan.five_hour.percent) : undefined} />;
}

/** How much is used, with a tick where today's line is (day × 10%) for who has one: over it is said in words, not only in colour. */
function Bar({ name, percent, resets, level, line = null, over = false, also }: { name: string; percent: number; resets: string | null; level: string; line?: number | null; over?: boolean; also?: string }) {
  const pct = Math.min(100, Math.max(0, percent));
  return (
    <div className="limit" data-level={level} data-over={over || undefined}>
      <p className="limit-words">
        <span>{name}</span>
        <span className="flex-1" />
        <span className="tabular-nums">{percent}%</span>
      </p>
      <div className="bar" role="meter" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} aria-label={name} aria-valuetext={t.weekSaid(percent, line, over)}>
        <i style={{ width: `${pct}%` }} />
        {line !== null && <b style={{ insetInlineStart: `${Math.min(100, line)}%` }} />}
      </div>
      <small className="flex gap-2">
        <span className="flex-1">{line === null ? also : over ? t.overLine(line) : t.underLine(line)}</span>
        {resets && <span>{t.resets(resets)}</span>}
      </small>
    </div>
  );
}
