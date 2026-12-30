import { ArrowLeft01Icon, ArrowRight01Icon, ArrowUp02Icon, Cancel01Icon, StopIcon } from "@hugeicons/core-free-icons";
import { Dialog } from "radix-ui";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { bridge } from "./bridge";
import { Conversation, Part, Queue } from "./chat";
import { draft, setDraft, useDraft } from "./drafts";
import { applyUpdate, since } from "./logic";
import { Heard, Mic, useHoldToTalk } from "./talk";
import { clearVoiceError, talkingTo, useVoice } from "./voice";
import { t } from "./words";
import type { Flow, Item, Job, Phase, Printed, Row, Which } from "./types";
import { Opens, useBack } from "./motion";
import { Button, Dots, Icon, IconButton } from "./ui";
import { HelperLine, Phases, size } from "./work";

/** One thing that runs under a session, whole, in a drawer over the chat: a subagent's conversation (with a box to write to it),
 *  a workflow with its phases and agents, or a command with what it prints. All of it live. */
export function Details({ open, session, which, now, onOpen, onBack, onClose }: { open: boolean; session: Row; which: Which; now: number; onOpen: (w: Which) => void; onBack?: () => void; onClose: () => void }) {
  const back = useBack(open);
  const frame: Frame = (title, under, live, children) => (
    <>
      <header className="drawer-head">
        {onBack && <IconButton label={t.back} i={ArrowLeft01Icon} onClick={onBack} />}
        <div className="min-w-0 flex-1">
          <Dialog.Title className="cut" dir="auto">{title}</Dialog.Title>
          <p className="text-dim cut">{under}</p>
        </div>
        {live && <Stop session={session} which={which} />}
        <Dialog.Close asChild><IconButton label={t.close} i={Cancel01Icon} /></Dialog.Close>
      </header>
      {children}
    </>
  );
  const View = VIEWS[which.what];
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="shade" />
        {/* The drawer itself takes the focus: on Close, its tooltip would show and catch the first Esc. */}
        <Dialog.Content className="drawer" aria-describedby={undefined} onCloseAutoFocus={back} onOpenAutoFocus={(e) => (e.preventDefault(), (e.currentTarget as HTMLElement).focus({ preventScroll: true }))}>
          <View key={`${session.name} ${which.id}`} session={session} id={which.id} now={now} onOpen={onOpen} frame={frame} />
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

type Frame = (title: string, under: string, live: boolean, children: ReactNode) => ReactNode;
interface ViewProps { session: Row; id: string; now: number; onOpen: (w: Which) => void; frame: Frame }
const VIEWS = { helper: HelperView, flow: FlowView, job: JobView };

/** Stops this one only. What it has done stays done. */
function Stop({ session, which }: { session: Row; which: Which }) {
  const [state, set] = useState<"" | "busy" | string>("");
  const stop = () => (set("busy"), void bridge.workStop(session.name, which).catch((e) => set(String(e))));
  return (
    <>
      {state && state !== "busy" && <small role="alert" className="max-w-56 self-center text-danger!">{t.notStopped(state)}</small>}
      <Button className="soft me-4" disabled={state === "busy"} title={t.stopKeeps} onClick={stop}><Icon i={StopIcon} size={16} />{state === "busy" ? t.stopping : t.stopThe[which.what]}</Button>
    </>
  );
}

function HelperView({ session, id, now, frame }: ViewProps) {
  const [items, setItems] = useState<Item[] | null>(null);
  const [earlier, setEarlier] = useState(false);
  const [info, setInfo] = useState<{ desc: string; activity: string; running: boolean; can_say: boolean; started: number; missing: boolean } | null>(null);
  const [gone, setGone] = useState(false);
  useEffect(() => {
    let stop = false;
    let fresh = true;
    const look = async () => {
      try {
        const a = await bridge.agentChat(session.name, id, fresh);
        if (stop) return;
        // Fresh until a look finds it: the host's reader only starts (from the top) on a look that does.
        if (a) fresh = false;
        // Not listed this time (one record read can fail through \\wsl.localhost): say so, but keep looking.
        setGone(!a);
        if (!a) setItems((old) => old ?? []);
        else {
          setInfo(a);
          const u = a.update;
          if (u) {
            setItems((old) => applyUpdate(u.from === 0 ? [] : old ?? [], u));
            setEarlier(u.earlier);
          } else if (a.missing) setItems((old) => old ?? []);
        }
      } catch {
        /* the next look tries again */
      }
      if (!stop) timer = window.setTimeout(look, 1000);
    };
    let timer = window.setTimeout(look, 0);
    return () => ((stop = true), clearTimeout(timer));
  }, [session.name, id]);
  const desc = info?.desc ?? "";
  const live = !!info?.running && !gone;
  // Conversation's own working line, for the agent.
  const row: Row = { ...session, name: desc || session.name, status: live ? "working" : "idle", activity: info?.activity ?? "", since_ms: info?.started ?? null, agents: 0, work: { helpers: [], flows: [], jobs: [] } };
  const mine = session.work.helpers.some((h) => h.id === id);
  return frame(desc || t.subagent, t.agentOf(session.name, gone ? t.agentGone : info ? (info.running ? t.agentRunning : t.agentDone) : ""), live && mine, <>
    {info?.missing && (items?.length ?? 0) === 0 ? <p className="flex-1 p-6 text-dim">{t.agentNoFile}</p> : <Conversation items={items ?? []} loading={items === null} earlier={earlier} row={row} now={now} />}
    {info && !gone && (info.can_say ? <Say session={session.name} id={id} name={desc} items={items ?? []} /> : <p className="px-7 pt-2 pb-5 text-center"><small>{info.running ? t.agentReadOnly : t.agentOver}</small></p>)}
  </>);
}

/** Where you write to a subagent. It reads it between two steps; until then it stands above the box. */
function Say({ session, id, name, items }: { session: string; id: string; name: string; items: Item[] }) {
  const to = `${session} › ${id}`;
  const text = useDraft(to);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [sent, setSent] = useState<{ text: string; after: number }[]>([]);
  const box = useRef<HTMLTextAreaElement | null>(null);
  const hold = useHoldToTalk(to, true);
  const said = talkingTo(useVoice(), to);
  useLayoutEffect(() => {
    const el = box.current!;
    el.style.height = "0";
    el.style.height = `${Math.min(el.scrollHeight, 160)}px`;
  }, [text]);
  // The drawer has the focus until this is there: what you type next is meant for the subagent.
  useEffect(() => {
    if (document.activeElement === box.current!.closest("[role=dialog]")) box.current!.focus({ preventScroll: true });
  }, []);
  const waits = sent.filter((s) => !items.some((x, i) => i >= s.after && x.kind === "you" && x.text.trim() === s.text));
  const send = async () => {
    const what = text.trim();
    if (!what || busy) return;
    setBusy(true);
    setError("");
    // Away at once: what is typed while it is on its way is the next one.
    setDraft(to, "");
    try {
      await bridge.helperSay(session, id, what);
      setSent([...waits, { text: what, after: items.length }]);
    } catch (e) {
      setDraft(to, [what, draft(to)].filter((x) => x.trim()).join("\n"));
      setError(t.notDelivered(name, String(e)));
    }
    setBusy(false);
    box.current?.focus();
  };
  return (
    <div className="dock">
      <Opens>{error && <p role="alert" className="strip bad"><span className="ps-1">{error}</span></p>}</Opens>
      <Opens>{waits.length > 0 && <Queue title={t.agentReadsNext} messages={waits.map((s) => s.text)} />}</Opens>
      <div className="say">
        <Heard to={to} />
        <textarea ref={(el) => ((box.current = el), hold.ref(el))} rows={1} dir="auto" readOnly={said} className="scroller" value={text} aria-label={t.message(name)} placeholder={t.messageOrTalk(name.length > 40 ? name.slice(0, 39) + "…" : name)}
          onChange={(e) => (setDraft(to, e.target.value), clearVoiceError())}
          onKeyUp={hold.up}
          onKeyDown={(e) => {
            if (hold.down(e)) return;
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) (e.preventDefault(), void send());
          }} />
        <Mic to={to} disabled={false} how={t.talkHere} />
        <button type="button" className="go" aria-label={t.send} title={t.agentSendHow} disabled={!text.trim() || busy || said} onClick={() => void send()}><Icon i={ArrowUp02Icon} size={22} /></button>
      </div>
    </div>
  );
}

/** The last there was: what has just left the list is still shown. */
function useKept<T>(now: T | undefined): T | undefined {
  const [kept, keep] = useState(now);
  if (now && now !== kept) keep(now);
  return now ?? kept;
}

function FlowView({ session, id, now, onOpen, frame }: ViewProps) {
  const f = useKept<Flow>(session.work.flows.find((f) => f.id === id));
  if (!f) return frame(t.workflow, t.agentGone, false, null);
  const s = size(f), live = f.ended === null;
  return frame(f.name, t.workflowOf(session.name, live ? t.agentRunning : t.outcome(f.outcome, s.all)), live, (
    <div className="scroller min-h-0 flex-1 overflow-y-auto px-7 pb-7" tabIndex={0}>
      {f.summary && <p dir="auto" className="select-text">{f.summary}</p>}
      <dl className="facts">
        <div><dt>{t.agentsDone}</dt><dd>{t.ofAll(s.done, s.all)}</dd></div>
        <div><dt>{t.phase}</dt><dd>{t.ofAll(s.phase, s.phases)}</dd></div>
        <div><dt>{live ? t.runningFor : t.ranFor}</dt><dd>{since(f.started, f.ended ?? now)}</dd></div>
      </dl>
      <Phases flow={f} />
      {live && s.all > 25 && <p className="mt-3"><small>{t.bigWorkflow}</small></p>}
      {f.phases.map((p, i) => <PhaseList key={i} phase={p} now={now} onOpen={onOpen} />)}
    </div>
  ));
}

function PhaseList({ phase: p, now, onOpen }: { phase: Phase; now: number; onOpen: (w: Which) => void }) {
  const live = p.helpers.filter((h) => h.ended === null), over = p.helpers.filter((h) => h.ended !== null);
  const [all, setAll] = useState(false);
  return (
    <section className="phase" data-state={p.state}>
      <h3><span className="cut" dir="auto">{p.title || t.otherAgents}</span>{p.state === "now" && <Dots />}<small className="tabular-nums">{p.helpers.length ? t.doneOf(over.length, p.helpers.length) : t.notStarted}</small></h3>
      {live.length > 0 && <ul className="runs">{live.map((h, i) => <li key={h.id ?? i}><HelperLine h={h} now={now} onOpen={onOpen} /></li>)}</ul>}
      {over.length > 0 && <button type="button" className="fold" aria-expanded={all} onClick={() => setAll(!all)}><Icon i={ArrowRight01Icon} size={16} /><small>{t.nDone(over.length)}</small></button>}
      <Opens>{all && <ul className="runs">{over.map((h, i) => <li key={h.id ?? i}><HelperLine h={h} now={now} onOpen={onOpen} /></li>)}</ul>}</Opens>
    </section>
  );
}

function JobView({ session, id, now, frame }: ViewProps) {
  const j = useKept<Job>(session.work.jobs.find((j) => j.id === id));
  const [out, setOut] = useState<Printed | null | undefined>(undefined);
  const live = j?.ended === null;
  const end = useRef<HTMLPreElement>(null);
  const stick = useRef(true);
  useEffect(() => {
    let stop = false, timer = 0;
    const look = async () => {
      const p = await bridge.jobOutput(session.name, id).catch(() => undefined);
      if (stop) return;
      if (p !== undefined) setOut((old) => (old && p && old.text === p.text ? old : p));
      if (live) timer = window.setTimeout(look, 1000);
    };
    void look();
    return () => ((stop = true), clearTimeout(timer));
  }, [session.name, id, live]);
  // At its end, unless you have scrolled up to read.
  useLayoutEffect(() => void (stick.current && end.current?.scrollTo({ top: end.current.scrollHeight })), [out]);
  if (!j) return frame(t.commandTitle, t.agentGone, false, null);
  return frame(j.what || t.commandTitle, t.commandOf(j.by ?? session.name, live ? t.runningSince(since(j.started, now)) : t.endedAgo(since(j.ended, now), since(j.started, j.ended!))), !!live, (
    <div className="flex min-h-0 flex-1 flex-col gap-3 px-7 pb-7">
      <div className="detail ran flex-none"><Part text={j.command} cut={false} lang="bash" copy={t.copyCommand} /></div>
      {out === undefined ? null : out === null ? <p className="text-dim">{t.noFileForIt}</p> : out.text.trim() ? <>
        <small>{out.cut ? t.printedEnd : t.printed}</small>
        <pre ref={end} dir="ltr" tabIndex={0} aria-label={t.printed} className="scroller printed" onScroll={(e) => (stick.current = e.currentTarget.scrollHeight - e.currentTarget.scrollTop - e.currentTarget.clientHeight < 4)}>{out.text}</pre>
      </> : <p className="text-dim">{live ? t.printedNothingYet : t.noOutput}</p>}
    </div>
  ));
}
