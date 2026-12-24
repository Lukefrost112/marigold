import { Settings02Icon } from "@hugeicons/core-free-icons";
import { UpdateLine, usePrefs } from "./settings";
import { HereLine } from "./share";
import { useEffect, useState } from "react";
import { bridge } from "./bridge";
import { t } from "./words";
import type { Limits } from "./types";
import { IconButton } from "./ui";

/** The bottom of the sidebar: how much of the week each agent here has used, and Settings. */
export function Foot({ onSettings }: { onSettings: (page?: "remote") => void }) {
  const p = usePrefs();
  return (
    <footer className="foot">
      <HereLine onLook={() => onSettings("remote")} />
      <UpdateLine />
      {p.limits && <LimitsLines />}
      <IconButton className="foot-settings" label={t.keyed(t.settings, "Ctrl+,")} i={Settings02Icon} size={18} onClick={() => onSettings()} />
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

/** One bar for each agent that says its numbers: Claude, Gemini, or both. */
export function LimitsLines() {
  const l = useLimits();
  if (!l || (!l.claude && !l.gemini)) return null;
  const c = l.claude, g = l.gemini, main = g && (g.week ?? g.five_hour);
  return (
    <div className="limits">
      {c && <Bar name={t.weekOf(t.agents.claude)} percent={c.percent} resets={c.resets} level={c.level} line={c.line} over={c.over} />}
      {g && main && <Bar name={(g.week ? t.weekOf : t.fiveHoursOf)(t.agents.gemini)} percent={main.percent} resets={main.resets} level={g.level} also={g.week && g.five_hour ? t.fiveHour(g.five_hour.percent) : undefined} />}
    </div>
  );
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
