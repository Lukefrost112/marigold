import { Add01Icon, ArrowUpRight01Icon, CircleIcon, Tick02Icon, WorkHistoryIcon } from "@hugeicons/core-free-icons";
import { Fragment, useEffect, useState, useSyncExternalStore, type ReactNode } from "react";
import { bridge } from "./bridge";
import { CopyButton } from "./markdown";
import { shortPath } from "./logic";
import { t } from "./words";
import { AIS, type Before, type Setup } from "./types";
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

export const aisHere = (s: Setup | null = known) => AIS.filter((a) => s?.[a]);

/** Let the agents here (Claude Code, agy, Codex) say when they need you, or stop that. */
export async function setHooks(on: boolean) {
  await bridge.setHooks(on);
  await ask();
}

const PARTS = ["no-wsl", "no-linux", "no-helper", "no-agent", "no-sign-in"] as const;

/** One command to copy. Always left to right. */
export const Command = ({ children }: { children: string }) => (
  <div className="command"><code dir="ltr">{children}</code><CopyButton label={t.copyCommand} text={() => children} /></div>
);

/** What is still to do before the first session, one thing at a time. It looks again by itself. */
export function SetUp({ setup, onJoin }: { setup: Setup; onJoin: () => void }) {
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
                      {part.also?.map((a) => <Fragment key={a.command}>
                        <p className="mt-4">{a.say}</p>
                        <Command>{a.command}</Command>
                        <small className="block">{a.then}</small>
                      </Fragment>)}
                    </>
                  )}
                </div>
              </li>
            );
          })}
        </ol>
        <Button className="mt-6 -ms-4" onClick={() => void bridge.openLink(t.guideUrl)}>{t.guide}<Icon i={ArrowUpRight01Icon} size={16} /></Button>
        <Button className="mt-6" onClick={onJoin}>{t.joinAsk}</Button>
      </div>
    </div>
  );
}

/** Everything is there, and nothing runs. */
export function NoSessions({ setup, onStart, onJoin }: { setup: Setup | null; onJoin: () => void; onStart: (how: "new" | "resume") => void }) {
  return (
    <div className="scroller grid min-h-0 flex-1 place-items-center overflow-y-auto p-8">
      <div className="first">
        <h1>{t.noSessions}</h1>
        <p className="mt-2 text-dim">{t.noSessionsText}</p>
        <div className="mt-6 flex flex-wrap gap-2">
          <Button className="main" onClick={() => onStart("new")}><Icon i={Add01Icon} />{t.newSession}</Button>
          <Button className="soft" onClick={() => onStart("resume")}><Icon i={WorkHistoryIcon} />{t.resume}</Button>
        </div>
        <Button className="mt-2 -ms-4" onClick={onJoin}>{t.joinAsk}</Button>
        {setup && !setup.hooks && <HooksAsk />}
      </div>
    </div>
  );
}

const useAgain = () => {
  const [state, set] = useState<"" | "busy" | { failed: string }>("");
  const run = (f: () => Promise<string | null | void>) => () => (set("busy"), void f().then((why) => set(why ? { failed: why } : ""), (e) => set({ failed: String(e) })));
  return { busy: state === "busy", failed: typeof state === "object" ? state.failed : null, open: run(bridge.restoreSessions), letGo: run(bridge.letGo) };
};

const NotOpened = ({ why }: { why: string }) => <div role="alert" className="mt-3 text-danger [overflow-wrap:anywhere]">{t.notOpened}{why.split("\n").map((l) => <p key={l}>{l}</p>)}</div>;

/** Nothing runs, but something did before the restart. */
export function OpenAgain({ left }: { left: Before[] }) {
  const again = useAgain();
  return (
    <div className="scroller grid min-h-0 flex-1 place-items-center overflow-y-auto p-8">
      <div className="first">
        <h1>{t.before(left.length)}</h1>
        <p className="mt-2 text-dim">{t.beforeText}</p>
        <ul className="again mt-6">{left.map((l) => <li key={l.name}><span className="cut" dir="auto">{l.name}</span><small className="cut" title={l.cwd}>{shortPath(l.cwd)}</small></li>)}</ul>
        {again.failed && <NotOpened why={again.failed} />}
        <div className="mt-6 flex flex-wrap gap-2">
          <Button className="main" disabled={again.busy} onClick={again.open}>{again.busy ? t.openingAgain : t.openAgain}</Button>
          <Button className="soft" title={t.letGoText} disabled={again.busy} onClick={again.letGo}>{t.letGo}</Button>
        </div>
      </div>
    </div>
  );
}

/** The same, above the sessions that run already. */
export function AgainCard({ left }: { left: Before[] }) {
  const again = useAgain();
  return (
    <section className="again-card" aria-label={t.before(left.length)}>
      <p title={left.map((l) => l.name).join(", ")}>{t.before(left.length)}</p>
      {again.failed && <NotOpened why={again.failed} />}
      <div className="flex flex-wrap gap-1">
        <Button className="soft" disabled={again.busy} onClick={again.open}>{again.busy ? t.openingAgain : t.openAgain}</Button>
        <Button title={t.letGoText} disabled={again.busy} onClick={again.letGo}>{t.letGo}</Button>
      </div>
    </section>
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
  <div className="strip"><p className="flex-1">{children}</p><Command>marigold keeper restart</Command></div>
);
