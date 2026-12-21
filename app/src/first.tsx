import { Add01Icon, ArrowUpRight01Icon, CircleIcon, Tick02Icon, WorkHistoryIcon } from "@hugeicons/core-free-icons";
import { useEffect, useState, useSyncExternalStore, type ReactNode } from "react";
import { bridge } from "./bridge";
import { CopyButton } from "./markdown";
import { t } from "./words";
import type { Setup } from "./types";
import { Button, Dots, Icon, cn } from "./ui";

/** What this machine has. As it was the last time, until it is asked; again by itself while something is missing. */
let known: Setup | null = JSON.parse(localStorage.getItem("setup") ?? "null") as Setup | null;
let asked = false;
let asking: Promise<void> | null = null;
const listeners = new Set<() => void>();
export const ask = () => (asking ??= bridge.setup().then((s) => {
  known = s;
  if (s.state === "ready") localStorage.setItem("setup", JSON.stringify(s));
  else localStorage.removeItem("setup");
  listeners.forEach((f) => f());
}, () => {}).finally(() => (asking = null)));

export function useSetup(): Setup | null {
  const s = useSyncExternalStore((f) => (listeners.add(f), () => void listeners.delete(f)), () => known);
  useEffect(() => void (asked || ((asked = true), ask())), []);
  return s;
}

export const hasGemini = () => known?.gemini ?? false;

/** Let Claude Code say when it needs you, or stop that. */
export async function setHooks(on: boolean) {
  await bridge.setHooks(on);
  await ask();
}

const PARTS = ["no-wsl", "no-linux", "no-helper", "no-claude", "no-sign-in"] as const;

/** One command to copy. Always left to right. */
export const Command = ({ children }: { children: string }) => (
  <div className="command"><code dir="ltr">{children}</code><CopyButton label={t.copyCommand} text={() => children} /></div>
);

/** What is still to do before the first session, one thing at a time. It looks again by itself. */
export function SetUp({ setup }: { setup: Setup }) {
  const at = PARTS.indexOf(setup.state as (typeof PARTS)[number]);
  useEffect(() => {
    const again = setInterval(() => document.visibilityState === "visible" && void ask(), 4000);
    return () => clearInterval(again);
  }, []);
  return (
    <div className="scroller grid min-h-0 flex-1 place-items-center overflow-y-auto p-8">
      <div className="first">
        <h1>{t.setUp}</h1>
        <p className="mt-2 text-dim">{t.setUpText}</p>
        <ol className="mt-8">
          {PARTS.map((p, i) => {
            const part = t.parts[p];
            return (
              <li key={p} aria-current={i === at ? "step" : undefined} className={cn("first-part", i < at && "had", i > at && "later")}>
                <span className="first-mark">{i < at ? <Icon i={Tick02Icon} size={18} /> : i === at ? <Dots label={t.lookingAgain} /> : <Icon i={CircleIcon} size={18} />}</span>
                <div className="min-w-0 flex-1">
                  <h2>{part.name}{i < at && <span className="sr-only">, {t.isThere}</span>}</h2>
                  {i === at && (
                    <>
                      <p className="mt-1">{part.where(setup.distro)}</p>
                      <Command>{part.command}</Command>
                      <small className="block">{part.then}</small>
                    </>
                  )}
                </div>
              </li>
            );
          })}
        </ol>
        <Button className="mt-6 -ms-4" onClick={() => void bridge.openLink(t.guideUrl)}>{t.guide}<Icon i={ArrowUpRight01Icon} size={16} /></Button>
      </div>
    </div>
  );
}

/** Everything is there, and nothing runs. */
export function NoSessions({ setup, onStart }: { setup: Setup | null; onStart: (how: "new" | "resume") => void }) {
  return (
    <div className="scroller grid min-h-0 flex-1 place-items-center overflow-y-auto p-8">
      <div className="first">
        <h1>{t.noSessions}</h1>
        <p className="mt-2 text-dim">{t.noSessionsText}</p>
        <div className="mt-6 flex flex-wrap gap-2">
          <Button className="main" onClick={() => onStart("new")}><Icon i={Add01Icon} />{t.newSession}</Button>
          <Button className="soft" onClick={() => onStart("resume")}><Icon i={WorkHistoryIcon} />{t.resume}</Button>
        </div>
        {setup && !setup.hooks && <HooksAsk />}
      </div>
    </div>
  );
}

function HooksAsk() {
  const [state, set] = useState<"" | "busy" | { failed: string }>("");
  const go = () => (set("busy"), void setHooks(true).then(() => set(""), (e) => set({ failed: String(e) })));
  return (
    <section className="first-ask">
      <h2>{t.hooksAsk}</h2>
      <p className="mt-1 text-dim">{t.hooksAskText}</p>
      {typeof state === "object" && <p role="alert" className="mt-2 text-danger [overflow-wrap:anywhere]">{state.failed}</p>}
      <Button className="soft mt-3" disabled={state === "busy"} onClick={go}>{state === "busy" ? t.hooksGoing : t.hooksYes}</Button>
    </section>
  );
}

/** Reading only: the service that runs the sessions is older than this window. */
export const OldService = ({ children }: { children: ReactNode }) => (
  <div className="strip"><p className="flex-1">{children}</p><Command>marigold keeper stop</Command></div>
);
