import { Add01Icon, ComputerArrowUpIcon, Files01Icon, RefreshIcon, UserMultiple02Icon, ArrowLeft01Icon } from "@hugeicons/core-free-icons";
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { Details } from "./agent";
import { ordered } from "./arrange";
import { bridge, line as wire } from "./bridge";
import { Ask, Conversation, Problem, Queue } from "./chat";
import { Composer } from "./composer";
import { arrived, stillOnWay, useOnWay } from "./drafts";
import { useStoppedWords } from "./voice";
import { settle } from "./focus";
import { applyUpdate, baseName, outputs, seen, since, statusLine, quiet } from "./logic";
import { Open } from "./markdown";
import { Leaving, Opens, useCalm } from "./motion";
import { Face, Mixed, mixed } from "./projects";
import { extra, goGuest, invite, lineNow, onLine, onLost, type Can, type GuestRow, type Page } from "./remote";
import { ModePick } from "./mode";
import { LimitsLines } from "./foot";
import { UpdateLine, useUpdates } from "./settings";
import { askThere } from "./share";
import { Side, type View } from "./side";
import { TitleBar, useSessions } from "./app";
import { Strip } from "./work";
import { LendPage, useLent } from "./lend";
import { t } from "./words";
import type { ChatEvent, Item, Mode, Question, Which } from "./types";
import { Boundary, Button, Dots, Icon, IconButton, State } from "./ui";

interface Chat { session: string; items: Item[]; earlier: boolean; queue: string[] }

/** The one session that is open: its chat as it comes, and what it asks. */
function useChat(name: string | undefined) {
  const [chat, setChat] = useState<Chat | null>(null);
  const [question, setQuestion] = useState<Question | null>(null);
  const on = useRef(0), items = useRef<Item[]>([]);
  useEffect(() => {
    const take = (e: ChatEvent) => {
      if (e.generation !== on.current || !e.update) return;
      items.current = applyUpdate(items.current.slice(0, e.update.from), { ...e.update, from: Math.min(e.update.from, items.current.length) });
      setChat({ session: e.session, items: items.current, earlier: e.update.earlier, queue: e.update.queue ?? [] });
    };
    const early: ChatEvent[] = [];
    const offs = [
      bridge.onChat((e) => (e.generation > on.current ? early.push(e) : take(e))),
      bridge.onQuestion((q) => q.session === name && setQuestion(q.question)),
      // The line came back: the whole chat comes again, and stands in place of this one.
      onLost((n) => ((on.current = n), (items.current = []))),
    ];
    setChat(null);
    setQuestion(null);
    items.current = [];
    let live = true;
    if (name) void bridge.select(name, null).then((n) => live && ((on.current = n), early.forEach(take)));
    return () => ((live = false), offs.forEach((f) => f()));
  }, [name]);
  return { chat: chat?.session === name ? chat : null, question };
}

/** Somebody else's sessions, in this Marigold. Only what the owner allows is drawn; the owner's side checks it again. */
export function GuestApp() {
  const line = useSyncExternalStore(onLine, lineNow);
  const data = useSessions();
  const [had, setHad] = useState(false);
  const [selected, setSelected] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [side, setSide] = useState<View | null>(null);
  const [which, setWhich] = useState<Which | null>(null);
  /** The subagent a file was opened from: closing the file leads back to it. */
  const [back, setBack] = useState<Which | null>(null);
  const [lending, setLending] = useState(false), lent = useLent(line.line === "on");
  const [starting, setStarting] = useState(false);
  const [wish, setWish] = useState<{ what: Can; asked: boolean } | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [mode, setMode] = useState<{ session: string; mode: Mode | null } | null>(null);
  const [turning, setTurning] = useState(false);
  useEffect(() => ((extra.saved = setSaved), bridge.onMode(setMode)), []);
  useStoppedWords();
  const [again, setAgain] = useState<string | null>(null);
  const [now, setNow] = useState(Date.now);
  useEffect(() => { const i = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(i); }, []);
  const join = useCallback(() => void wire.join(invite() ?? "").catch((e) => setError(String(e))), []);
  useEffect(() => (join(), () => void wire.leave()), [join]);
  useEffect(() => void (line.line === "on" && setHad(true)), [line]);
  const rows = useMemo(() => ordered(data?.rows ?? [], data?.projects) as GuestRow[], [data]);
  const row = rows.find((r) => r.name === selected) ?? null;
  useEffect(() => void (selected === null && rows[0] && setSelected(rows[0].name)), [rows, selected]);
  const pick = (name: string) => (setSelected(name), setLending(false), setStarting(false), setAgain(null), setSaved(null), setWish(null), setSide(null), setWhich(null), setBack(null), setError(null), settle());
  const rooms = (data?.projects ?? []).filter((p) => (p as { new?: boolean }).new).map((p) => p.name);
  const may = (c: Can) => !!row?.can.includes(c);
  const { chat, question } = useChat(row?.name);
  const ways = useOnWay(row?.name ?? "");
  const onWay = useMemo(() => (chat ? stillOnWay(ways, chat.items, chat.queue) : ways), [ways, chat, now]);
  useEffect(() => void (row && chat && arrived(row.name, chat.items, chat.queue)), [row, chat]);
  const busy = row?.status === "working";
  const items = useMemo(() => chat && [...chat.items, ...onWay.filter((w) => !(w.queued && busy)).map((w): Item => ({ kind: "you", text: w.text.replace(/^guest-picture:.*$/gm, "").trim(), cut: false, from: null, going: true }))], [chat, onWay, busy]);
  const { made, files } = useMemo(() => outputs(items ?? []), [items]);
  const canFiles = may("files");
  const open = useMemo(() => {
    const all = canFiles ? [...made, ...files] : [];
    return { known: new Set(all.map((o) => baseName(o.path))), error: setError, file: (path: string) => canFiles ? setSide(all.find((o) => o.path === path) ?? { path, title: baseName(path), url: null, made: false }) : setError("That file isn't shared.") };
  }, [made, files, canFiles]);
  const queued = [...(chat?.queue ?? []), ...onWay.filter((w) => w.queued && busy).map((w) => w.text)];
  const waiting = row?.status === "waiting";
  const sendQueued = queued.length > 0 && busy && may("write") ? () => (setError(null), void bridge.sendNow(row!.name, "").catch((e) => setError(String(e)))) : undefined;
  const connected = line.line === "on";
  const calm = useRef<HTMLDivElement>(null);
  useCalm(calm);
  useUpdates();

  return (
    <Mixed.Provider value={mixed(rows)}>
    <div className="flex h-full flex-col">
      <TitleBar />
      <div className="room">
        <nav aria-label={t.shared} className="pane">
          <header><h2>{t.shared}</h2>{connected && rooms.length > 0 && <IconButton label={t.startIn} i={Add01Icon} aria-pressed={starting} onClick={() => setStarting(!starting)} />}</header>
          {starting && rooms.length > 0 && <Start rooms={rooms} onStarted={pick} />}
          <div className="rows scroller">
            {connected || had ? rows.map((r) => (
              <button key={r.name} type="button" className="row" data-s={seen(r)} aria-current={(!lending && r.name === selected) || undefined} onClick={() => pick(r.name)}>
                <Face row={r} />
                <span className="words">
                  <span className="name cut" dir="auto">{r.name}</span>
                  <small><State status={r.status} failed={r.failed} still={!!quiet(r, now)} /><span className="line" dir="auto">{statusLine(r) || t.ready}</span><time>{since(r.since_ms, now)}</time></small>
                </span>
              </button>
            )) : null}
          </div>
          <footer className="foot"><UpdateLine /><LimitsLines />{had && <Button className="justify-start" aria-pressed={lending} data-wants={!!lent?.asked.length || undefined} onClick={() => setLending(!lending)}><Icon i={ComputerArrowUpIcon} size={18} /><span className="cut">{!lent?.asked.length ? (lent?.runs ? t.lendRuns : lent?.on ? t.lendOn : t.lendTitle) : t.lendAsked}</span></Button>}<Button className="justify-start" onClick={() => goGuest(false)}><Icon i={ArrowLeft01Icon} size={18} />{t.toMine}</Button></footer>
        </nav>
        <main className="relative min-w-0 flex-1">
          {!had || !data ? <div className="pane h-full"><Before line={line} error={error} onAgain={join} /></div> : lending ? <div className="pane h-full"><LendPage lent={lent} /></div> : !row ? (
            <div className="pane h-full"><Middle title={selected && rows.length ? t.sharedGone : t.nothingShared} text={selected && rows.length ? undefined : t.nothingSharedText} /></div>
          ) : (
            <Open.Provider value={open}>
              <div className="flex h-full gap-2.5">
                <div className="pane min-w-0 flex-1">
                  <header className="head">
                    <Face row={row} />
                    <div><h1 className="cut" dir="auto">{row.name}</h1><small className="cut">{t.agentIn(t.agents[row.agent], baseName(row.cwd))}</small></div>
                    {row.agent === "claude" && may("write") && may("run") && mode?.session === row.name && mode.mode && <ModePick row={row} mode={mode.mode} only={["plan", "manual", "edits"]} busy={turning} disabled={!connected || turning || row.status !== "idle"} onPick={(to) => (setTurning(true), setError(null), void bridge.setMode(row.name, to).catch((e) => setError(String(e))).finally(() => setTurning(false)))} onClosed={() => {}} />}
                    {lent?.on && row.agent !== "other" && may("write") && <IconButton label={t.runMine} i={ComputerArrowUpIcon} disabled={!connected} onClick={() => askThere(row.name, t.theGuest)} />}
                    {row.pages && may("write") && may("run") && <IconButton label={t.again} i={RefreshIcon} disabled={!connected} onClick={() => setAgain(row.name)} />}
                    {row.agent === "claude" && may("write") && !may("run") && <IconButton label={t.notAllowed(t.again)} className="opacity-45" i={RefreshIcon} disabled={!connected} onClick={() => setWish({ what: "run", asked: false })} />}
                    {!canFiles && <IconButton label={t.notAllowed(t.files)} className="opacity-45" i={Files01Icon} disabled={!connected} onClick={() => setWish({ what: "files", asked: false })} />}
                    {canFiles && (files.length > 0 || side) && <IconButton label={t.files} i={Files01Icon} aria-pressed={!!side} onClick={() => setSide(side ? null : (made[0] ?? files[0]!))} />}
                  </header>
                  {items?.length === 0 ? <Middle title={t.nothingSaid} /> : <Boundary of={items} fallback={<Middle title={t.notDrawn} text={t.notDrawnText} />}><Conversation key={row.name} items={items ?? []} loading={!items} earlier={chat?.earlier ?? false} row={row} now={now} sent={onWay.find((w) => !w.queued)?.at} jump={null} running={undefined} own /></Boundary>}
                  <div className="dock">
                    <Opens>{!connected && <p role="status" className="strip"><Dots />{t.brokeOff}</p>}</Opens>
                    <Opens>{error && <Problem onClose={() => setError(null)}>{error}</Problem>}</Opens>
                    <Opens>{waiting && question && <Ask name={row.name} agent={t.agents[row.agent]} question={question} items={items ?? []} locked={!connected} onError={setError} />}</Opens>
                    {again === row.name && (
                      <div className="strip justify-between gap-3" role="alertdialog" aria-label={t.againSure(row.name)}>
                        <span className="min-w-0"><b className="font-medium">{t.againSure(row.name)}</b><small className="block text-dim">{t.againText}</small></span>
                        <span className="flex flex-none gap-1"><Button autoFocus onClick={() => setAgain(null)}>{t.cancel}</Button><Button className="soft" onClick={() => (setAgain(null), void extra.again(row.name).catch((e) => setError(String(e))))}>{t.again}</Button></span>
                      </div>
                    )}
                    {row.pages?.map((p) => <PageLine key={p.port} name={row.name} page={p} locked={!connected} onError={setError} />)}
                    <Opens>{waiting && chat && !question && !row.pages?.some((p) => p.plan) && <p className="strip bg-(--tint)">{t.asksOwner(row.name)}</p>}</Opens>
                    {may("run") && <Strip key={`runs ${row.name}`} show row={row} now={now} onOpen={setWhich} />}
                    <Opens>{queued.length > 0 && <Queue title={t.queue(t.agents[row.agent])} messages={queued} onNow={sendQueued} />}</Opens>
                    {wish && !may(wish.what) && (
                      <div className="strip justify-between gap-3" role="status">
                        <span className="min-w-0">{wish.asked ? t.wished : t.wishText[wish.what as "write"]}</span>
                        <span className="flex flex-none gap-1"><Button onClick={() => setWish(null)}>{wish.asked ? t.ok : t.cancel}</Button>{!wish.asked && <Button className="soft" onClick={() => void extra.wish(row.name, wish.what).then(() => setWish({ ...wish, asked: true }), (e) => (setWish(null), setError(String(e))))}>{t.wishAsk}</Button>}</span>
                      </div>
                    )}
                    <Opens>{saved && <p role="status" className="strip justify-between gap-3"><span className="min-w-0 [overflow-wrap:anywhere]">{t.savedTo(saved)}</span><Button className="flex-none" onClick={() => setSaved(null)}>{t.ok}</Button></p>}</Opens>
                    {may("write") ? <Composer key={`box ${row.name}`} row={{ ...row, agent: "other" }} blocked={waiting} notYou={!question} locked={false} onError={setError} onNow={sendQueued} hurry={row.agent !== "other"} /> : <div className="strip justify-between gap-3"><span>{row.account ? t.shutChatgpt : t.readsOnly}</span>{!wish && !row.account && <Button className="flex-none" disabled={!connected} onClick={() => setWish({ what: "write", asked: false })}>{t.askWrite}</Button>}</div>}
                  </div>
                </div>
                {side && <div ref={calm} className="aside h-full w-1/2"><Side now={side} cwd={row.cwd} made={made} files={files} changes={[]} onPick={setSide} onClose={() => (setSide(null), back && setWhich(back), setBack(null))} onKey={() => false} onError={setError} /></div>}
              </div>
              <Leaving of={which}>{(w, o) => <Open.Provider value={{ ...open, file: (path) => (canFiles && (setWhich(null), setBack(w)), open.file(path)) }}><Details open={o} session={row} which={w} now={now} onOpen={setWhich} onClose={() => setWhich(null)} /></Open.Provider>}</Leaving>
            </Open.Provider>
          )}
        </main>
      </div>
    </div>
    </Mixed.Provider>
  );
}

/** A session of their own, where the owner lets them. */
function Start({ rooms, onStarted }: { rooms: string[]; onStarted: (name: string) => void }) {
  const [room, setRoom] = useState(rooms[0]!), [name, setName] = useState(""), [busy, setBusy] = useState(false), [error, setError] = useState<string | null>(null);
  const go = () => (setBusy(true), setError(null), extra.begin(room, name.trim()).then(onStarted, (e) => (setError(String(e)), setBusy(false))));
  return (
    <form className="flex flex-col gap-2 px-3 pb-3" aria-label={t.startIn} onSubmit={(e) => (e.preventDefault(), name.trim() && !busy && void go())}>
      {rooms.length > 1 && <div role="radiogroup" aria-label={t.startIn} className="-ms-2 flex flex-wrap gap-1">{rooms.map((r) => <Button key={r} role="radio" aria-checked={r === room} onClick={() => setRoom(r)}>{r}</Button>)}</div>}
      <input className="field" autoFocus dir="auto" maxLength={30} placeholder={t.startWhat} aria-label={t.startWhat} value={name} onChange={(e) => setName(e.target.value)} />
      <small className="text-dim">{t.startAbout(room)}</small>
      {error && <p role="alert" className="text-danger">{error}</p>}
      <Button type="submit" className="main self-end" disabled={busy || !name.trim()}>{busy ? <Dots /> : t.startGo}</Button>
    </form>
  );
}

/** A web page of the session: it opens in this computer's browser, through the same line. */
function PageLine({ name, page, locked, onError }: { name: string; page: Page; locked: boolean; onError: (e: string) => void }) {
  const [opened, setOpened] = useState("");
  return (
    <div className="strip justify-between gap-3" role="status">
      <span className="min-w-0"><b className="font-medium">{page.plan ? t.planPage : t.webPage(page.port)}</b><small className="block text-dim" title={opened || undefined}>{opened ? t.pageOpened : page.plan ? t.planPageText : t.webPageText}</small></span>
      <Button className="soft flex-none" disabled={locked} onClick={() => void wire.page(name, page.port).then(setOpened, (e) => onError(String(e)))}>{t.openPage}</Button>
    </div>
  );
}

const Middle = ({ title, text, children }: { title: string; text?: string; children?: ReactNode }) => (
  <div role="status" className="scroller grid min-h-0 flex-1 place-items-center overflow-y-auto p-8 text-center">
    <div className="max-w-md"><h1 className="text-balance">{title}</h1>{text && <p className="mt-2 text-dim text-balance">{text}</p>}{children}</div>
  </div>
);

/** Before the first time they are in. */
function Before({ line, error, onAgain }: { line: ReturnType<typeof lineNow>; error: string | null; onAgain: () => void }) {
  if (error) return <Middle title={error}><Button className="soft mt-6" onClick={() => goGuest(false)}>{t.toMine}</Button></Middle>;
  if (line.line === "wait") return <Middle title={t.waitTitle} text={t.waitText}><p className="four" dir="ltr">{line.words}</p></Middle>;
  if (line.line === "off") return line.refused ? <Middle title={t.refused} text={t.refusedText}><Button className="soft mt-6" onClick={onAgain}>{t.tryAgain}</Button></Middle> : <Middle title={t.notSharing} text={t.notSharingText} />;
  return <Middle title={t.calling}><span className="mt-4 inline-block"><Icon i={UserMultiple02Icon} size={28} /></span></Middle>;
}
