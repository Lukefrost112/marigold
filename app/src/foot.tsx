import { ArrowDown01Icon, CheckmarkCircle02Icon, CircleIcon, MinusSignCircleIcon, Clock01Icon, Settings02Icon } from "@hugeicons/core-free-icons";
import { usePrefs } from "./settings";
import { useCallback, useEffect, useState } from "react";
import { bridge } from "./bridge";
import { t } from "./words";
import type { Claude, Limits, Msg, Synapse } from "./types";
import { Opens } from "./motion";
import { Icon, IconButton, cn } from "./ui";

/** The bottom of the sidebar: Synapse (folds open) and the two limits. */
export function Foot({ onSettings }: { onSettings: () => void }) {
  const p = usePrefs();
  return (
    <footer className="foot">
      {p.synapse && <SynapseSection />}
      {p.limits && <LimitsLines />}
      <IconButton className="foot-settings" label={t.keyed(t.settings, "Ctrl+,")} i={Settings02Icon} size={18} onClick={onSettings} />
    </footer>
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

function LimitsLines() {
  const l = useLimits();
  if (!l || (!l.claude && !l.gemini)) return null;
  const g = l.gemini;
  return (
    <div className="limits">
      {l.claude && <ClaudeLine c={l.claude} />}
      {g && (
        <p className="limit-words">
          <span>{t.gemini}</span>
          <span className="flex-1" />
          {g.five_hour && <span title={g.five_hour.resets ? t.resets(g.five_hour.resets) : undefined}>{t.fiveHour(g.five_hour.percent)}</span>}
          {g.week && <span title={g.week.resets ? t.resets(g.week.resets) : undefined}>{t.week(g.week.percent)}</span>}
        </p>
      )}
    </div>
  );
}

/** Week used, with a tick where today's line is (day × 10%): over it is said in words, not only in colour. */
function ClaudeLine({ c }: { c: Claude }) {
  const pct = Math.min(100, Math.max(0, c.percent));
  return (
    <div className="claude-limit" data-level={c.level} data-over={c.over || undefined}>
      <p className="limit-words">
        <span>{t.claudeWeek}</span>
        <span className="flex-1" />
        <span className="tabular-nums">{c.percent}%</span>
      </p>
      <div className="bar" role="meter" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} aria-label={t.claudeWeek} aria-valuetext={t.weekSaid(c.percent, c.line, c.over)}>
        <i style={{ width: `${pct}%` }} />
        {c.line !== null && <b style={{ insetInlineStart: `${Math.min(100, c.line)}%` }} />}
      </div>
      <small className="flex gap-2">
        <span className="flex-1">{c.line === null ? "" : c.over ? t.overLine(c.line) : t.underLine(c.line)}</span>
        {c.resets && <span>{t.resets(c.resets)}</span>}
      </small>
    </div>
  );
}

const SHOWN = 4;
const KEY = "synapse-open";

function SynapseSection() {
  const [open, setOpen] = useState(() => localStorage.getItem(KEY) === "1");
  const [all, setAll] = useState(false);
  const [s, set] = useState<Synapse | null | undefined>(undefined);
  const read = useCallback(() => void bridge.synapse(open).then(set), [open]);
  useEffect(() => {
    read();
    return bridge.onSynapse(read);
  }, [read]);
  if (s === null) return null; // Synapse is off.
  const toggle = () => setOpen((o) => (localStorage.setItem(KEY, o ? "0" : "1"), !o));
  const shown = s ? (all ? s.messages : s.messages.slice(0, SHOWN)) : [];
  return (
    <section className="synapse" aria-label={t.synapse}>
      <button type="button" className="syn-head" aria-expanded={open} onClick={toggle}>
        <span className="font-medium">{t.synapse}</span>
        {s?.bots.map((b) => <span key={b.name} className="bot" data-on={b.online || undefined} title={`${b.label}: ${b.online ? t.online : t.offline}${b.context ? ` · ${b.context}` : ""}`} aria-hidden />)}
        <span className="flex-1" />
        {s && s.waiting > 0 && <span className="waiting">{t.waitingCount(s.waiting)}</span>}
        {s?.paused && <small>{t.paused}</small>}
        <Icon i={ArrowDown01Icon} size={16} />
      </button>
      <Opens>{open && (
        <div className="syn-body">
          {s === undefined || s.state === "loading" ? <small className="block px-3">{t.loadingSynapse}</small> : (
            <>
              {s.state === "offline" && <small className="block px-3">{s.age_s !== null ? t.synapseStale(ago(s.age_s)) : t.synapseDown}</small>}
              {s.messages.length === 0 ? <small className="block px-3">{t.noMessages}</small> : (
                <ul className="syn-list">{shown.map((m) => <Message key={m.id} m={m} />)}</ul>
              )}
              {s.messages.length > SHOWN && <button type="button" className="btn small-text" onClick={() => setAll((a) => !a)}>{all ? t.showFewer : t.showAllN(s.messages.length)}</button>}
            </>
          )}
        </div>
      )}</Opens>
    </section>
  );
}

function ago(s: number): string {
  if (s < 60) return t.secondsAgo(s);
  if (s < 3600) return t.minutesAgo(Math.round(s / 60));
  if (s < 86400) return t.hoursAgo(Math.round(s / 3600));
  return t.daysAgo(Math.round(s / 86400));
}

/** One line: its state as a shape, who, what they asked, when. Opens to the answer. */
function Message({ m }: { m: Msg }) {
  const [open, setOpen] = useState(false);
  const shape = m.open ? (m.late ? Clock01Icon : CircleIcon) : m.stage === "answered" ? CheckmarkCircle02Icon : MinusSignCircleIcon;
  return (
    <li>
      <button type="button" className={cn("syn-msg", m.late && "late")} aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <span className="syn-state" title={m.late ? t.late : m.stage}><Icon i={shape} size={16} /></span>
        <span className="cut flex-1" dir="auto"><span className="font-medium text-text">{m.who}</span> {m.text}</span>
        <small>{ago(m.ago_s)}</small>
      </button>
      {open && (
        <div className="syn-more">
          <small className="block">{[m.source, m.chat].filter(Boolean).join(" · ")}{m.by ? ` · ${m.by}` : ""}</small>
          <p dir="auto">{m.replies[0] ?? m.reply}</p>
        </div>
      )}
    </li>
  );
}
