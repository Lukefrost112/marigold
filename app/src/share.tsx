import { ArrowDown01Icon, ComputerArrowUpIcon, Tick02Icon, UserMultiple02Icon } from "@hugeicons/core-free-icons";
import { DropdownMenu, Switch } from "radix-ui";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { bridge } from "./bridge";
import { Command, useSetup } from "./first";
import { FolderBrowser } from "./folders";
import { goGuest, invite, keepInvite, type Can, type Ctl, type Glance, type Of, type Remote } from "./remote";
import { setDraft, draft } from "./drafts";
import { t } from "./words";
import { Button, cn, Dots, Icon, IconButton } from "./ui";

type Level = keyof typeof t.levels;
const GIVES: Record<Exclude<Level, "private">, Can[]> = {
  none: [], see: ["see"], write: ["see", "write"], work: ["see", "write", "answer", "files", "run"], all: ["see", "write", "answer", "files", "run", "approve", "pages"],
};
const levelOf = (can: Can[]): Level => (can.includes("approve") ? "all" : can.includes("files") ? "work" : can.includes("write") ? "write" : can.includes("see") ? "see" : "none");
const clock = (s: number) => new Date(s * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

// ---------------------------------------------------------------------------
// Is it on, and who is here? Looked at all the time while it is on, so the sidebar can say it.
// ---------------------------------------------------------------------------

let glance: Glance | null = null;
const listeners = new Set<() => void>();
let next = 0;
/** Now, and again by itself: soon while it is on. */
async function peek() {
  clearTimeout(next);
  const g = await bridge.glance().catch(() => null);
  if (JSON.stringify({ ...g, state: { ...g?.state, seen: 0 } }) !== JSON.stringify({ ...glance, state: { ...glance?.state, seen: 0 } })) (glance = g), listeners.forEach((f) => f());
  // On, and nothing runs: the computer was restarted. It starts again, and the sidebar says that it is on.
  if (g?.on && !g.runs) await bridge.remote({ do: "state" }).catch(() => {});
  clearTimeout(next);
  next = window.setTimeout(() => void peek(), g?.on ? 2000 : 15_000);
}
export function useGlance(): Glance | null {
  useEffect(() => void (next || peek()), []);
  return useSyncExternalStore((f) => (listeners.add(f), () => void listeners.delete(f)), () => glance);
}

/** At the bottom of the sidebar while sessions are shared: who is here, and the way to end it at once. */
export function HereLine({ onLook }: { onLook: () => void }) {
  const g = useGlance();
  const [failed, setFailed] = useState(false);
  if (!g?.on) return null;
  const { guest, state } = g, knocks = !!state?.waiting, wants = knocks || !!g.wishes, full = g.full_until && guest ? g.full_until : null, trust = guest ? g.trust : null;
  return (
    <div className="here" data-here={state?.here || undefined} data-wants={wants || undefined} data-full={(!wants && !!(full || trust)) || undefined} role="status">
      <button type="button" className="here-who" onClick={onLook}><Icon i={UserMultiple02Icon} size={18} /><span className="cut flex-1">{knocks ? t.wantsIn : wants ? t.wishes(guest?.name ?? t.guest) : full ? t.fullLeft(guest!.name, full - Date.now() / 1000) : trust ? t.trustLeft(guest!.name, trust.until && trust.until - Date.now() / 1000) : guest && state?.here ? (state.at ? t.isIn(guest.name, state.at) : t.isHere(guest.name)) : t.isOn}</span></button>
      {knocks ? <Button onClick={onLook}>{t.look}</Button> : <Button onClick={() => void bridge.remote({ do: "off" }).then(() => (setFailed(false), peek()), () => setFailed(true))}>{failed ? t.tryAgain : t.cutOff}</Button>}
    </div>
  );
}

/** Puts the words for it into the box: the person says what, and sends it. */
export const askThere = (session: string, who: string) => (setDraft(session, [draft(session).trim(), t.runThere(who)].filter(Boolean).join("\n")), (document.querySelector(".dock textarea") as HTMLElement | null)?.focus());

/** In a session's head, while the guest's computer helps and may have this project. */
export function RunThere({ name, cwd }: { name: string; cwd: string }) {
  const g = useGlance(), who = g?.guest?.name;
  if (!who || !g.state?.here || !g.state.helper?.on || !g.lend?.some((d) => cwd === d || cwd.startsWith(`${d}/`))) return null;
  return <IconButton label={t.runOn(who)} i={ComputerArrowUpIcon} onClick={() => askThere(name, who)} />;
}

const mb = (b: number) => (b < 1 << 20 ? `${Math.ceil(b / 1024)} KB` : `${(b / (1 << 20)).toFixed(1)} MB`);

/** The guest's computer runs a build or a test: for which projects their files may go there. */
function Theirs({ r, who, helper, busy, run }: { r: Remote; who: string; helper: NonNullable<Glance["state"]>["helper"]; busy: boolean; run: (c: Ctl) => Promise<void> }) {
  const [look, setLook] = useState<{ dir: string; files: string[]; bytes: number; stay: string[]; part?: boolean } | null>(null), [error, setError] = useState<string | null>(null), [adding, setAdding] = useState(false);
  const see = (dir: string) => (setError(null), void bridge.remoteFiles(dir).then(setLook, (e) => setError(String(e))));
  // Asked from the end of the list, it stands above it: all of it has to be seen, not only the button that has the focus.
  const top = useRef<HTMLDivElement>(null);
  useEffect(() => { if (look || error) top.current?.scrollIntoView({ block: "nearest" }); }, [look, error]);
  const tops = r.tops ?? [];
  if (!r.guest) return null;
  return (
    <>
      <h3 className="label mt-4 px-1">{t.theirs(who)}</h3>
      <p className="px-3 text-dim">{t.theirsAbout(who)}</p>
      <p className="px-3" role="status">{helper?.on ? (helper.busy ? t.theirsBusy : t.theirsOn(helper.cores, helper.memory_gb, helper.apart)) : t.theirsOff(who)}</p>
      <div ref={top}>
      {error && <p role="alert" className="px-3 text-danger">{error}</p>}
      {look && (
        <div className="sure" role="alertdialog" aria-label={t.lendSure(who, look.dir.split("/").pop()!)}>
          <b>{t.lendSure(who, look.dir.split("/").pop()!)}</b>
          <p>{look.part ? t.lendBig(look.files.length, mb(look.bytes)) : t.lendText(look.files.length, mb(look.bytes), Math.ceil(look.bytes / 51200 / 60))}</p>
          <details><summary>{t.lendFiles(look.files.length)}</summary><pre className="scroller max-h-48 overflow-auto text-[12px]" dir="ltr" tabIndex={0}>{look.files.join("\n")}</pre></details>
          <details><summary>{t.lendStay(look.stay.length)}</summary><pre className="scroller max-h-48 overflow-auto text-[12px]" dir="ltr" tabIndex={0}>{look.stay.join("\n") || t.none}</pre></details>
          <div className="flex justify-end gap-2"><Button autoFocus onClick={() => setLook(null)}>{t.cancel}</Button><Button className="main" disabled={busy} onClick={() => void run({ do: "lend", dir: look.dir, on: true }).then(() => setLook(null))}>{t.wishYes}</Button></div>
        </div>
      )}
      </div>
      {tops.length === 0 && <p className="px-3 text-dim">{t.lendNone}</p>}
      {tops.map((d) => (
        <label key={d} className="setting">
          <span className="flex min-w-0 flex-col"><span className="cut" dir="auto">{d.split("/").pop()}</span><small className="cut" dir="ltr">{d}</small></span>
          <Switch.Root className="switch" aria-label={t.mayHave(who, d.split("/").pop()!)} checked={!!r.lend?.includes(d)} disabled={busy} onCheckedChange={(on) => (setError(null), on ? see(d) : (setLook(null), void run({ do: "lend", dir: d, on })))}><Switch.Thumb className="switch-thumb" /></Switch.Root>
        </label>
      ))}
      {adding ? <div className="px-3"><FolderBrowser at="~/Projects" onBack={() => setAdding(false)} onPick={(dir) => (setAdding(false), setLook(null), see(dir))} /></div>
        : <Button className="soft self-start ms-3" disabled={busy} onClick={() => (setLook(null), setError(null), setAdding(true))}>{t.lendAdd}</Button>}
    </>
  );
}

/** Settings > Remote. Without a Linux there is nothing to share, but one can still be a guest. */
export function RemotePage() {
  const setup = useSetup();
  return setup && ["no-wsl", "no-linux", "no-helper"].includes(setup.state) ? <Join first /> : <><Mine /><Join /></>;
}

function Mine() {
  const setup = useSetup();
  const [r, setR] = useState<Remote | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [sure, setSure] = useState<{ title: string; text: string; yes: string; go: () => void; more?: [string, () => void][] } | null>(null);
  const run = async (c: Ctl) => {
    setBusy(true);
    try {
      setR(await bridge.remote(c));
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
      void peek();
    }
  };
  useEffect(() => {
    void run({ do: "state" });
  }, []);
  // Only who is here changes by itself: that is in the quick look.
  const g = useGlance(), state = g?.state ?? r?.state;
  const known = g?.guest?.name;
  useEffect(() => void (r && known !== r.guest?.name && run({ do: "state" })), [known]);
  const asked = g?.wishes ?? 0;
  useEffect(() => void (r && asked !== (r.wishes?.length ?? 0) && run({ do: "state" })), [asked]);
  const who = r?.guest?.name ?? t.guest.toLowerCase();
  const give = (of: Of, name: string, free: boolean, level: Level) => {
    const one = "session" in of ? of.session.name : null;
    const go = async (c: Ctl) => (one && (r!.private.includes(one) || r!.sessions.some((s) => s.name === one && s.private)) && (await run({ do: "private", name: one, on: false })), run(c));
    if (level === "private") return void run({ do: "private", name: one!, on: true });
    const ctl: Ctl = { do: "give", of, can: GIVES[level] };
    if (free && GIVES[level].includes("write")) return setSure({ title: t.freeTitle(name), text: t.freeText(who), yes: t.shareAnyway, go: () => void go(ctl) });
    void go(ctl);
  };
  return (
    <div className="flex flex-col gap-2">
      <p className="px-3 text-dim">{t.remoteAbout}</p>
      {error && <p role="alert" className="px-1 text-danger [overflow-wrap:anywhere]">{error}</p>}
      {!r ? !error && <p className="px-1"><Dots label={t.lookingAgain} /></p> : (
        <>
          <label className="setting">
            <span className="flex flex-col"><span>{t.sharing}</span><small>{busy && !r.on ? t.sharingStarts : r.on ? t.sharingOn(r.until ? clock(r.until) : null) : t.sharingOff}</small></span>
            <Switch.Root className="switch" aria-label={t.sharing} checked={r.on} disabled={busy} onCheckedChange={(on) => void run({ do: on ? "on" : "off" } as Ctl)}><Switch.Thumb className="switch-thumb" /></Switch.Root>
          </label>
          {r.on && (
            <div className="setting"><span id="how-long">{t.forHours}</span><div role="radiogroup" aria-labelledby="how-long" className="flex flex-wrap justify-end gap-1">
              {([undefined, 4, 12] as const).map((h) => <Button key={h ?? 0} role="radio" aria-checked={h ? !!r.until && Math.abs(r.until - Date.now() / 1000 - h * 3600) < 3600 * (h === 4 ? 4 : 7) && (h === 12) === (r.until - Date.now() / 1000 > 4 * 3600) : !r.until} onClick={() => void run(h ? { do: "on", hours: h } : { do: "on" })}>{h ? t.hours(h) : t.forGood}</Button>)}
            </div></div>
          )}

          <h3 className="label mt-4 px-1">{t.guest}</h3>
          {r.guest ? (
            <div className="setting">
              <span className="flex min-w-0 flex-col"><span className="cut" dir="auto">{r.guest.name}</span><small>{r.on && state?.here ? t.guestHere(state.at) : t.guestAway}</small></span>
              <Button onClick={() => setSure({ title: t.guestRemoveSure(r.guest!.name), text: t.guestRemoveText, yes: t.guestRemove, go: () => void run({ do: "forget" }) })}>{t.guestRemove}</Button>
            </div>
          ) : r.on && state?.waiting ? <LetIn key={state.waiting[0]} words={state.waiting[1]} busy={busy} onYes={(name) => void run({ do: "allow", key: state.waiting![0], name })} onNo={() => void run({ do: "refuse" })} /> : (
            <div className="px-3">
              <p>{t.inviteText}</p>
              <Command>{r.invite}</Command>
              <small className="block">{t.inviteNotSecret}</small>
            </div>
          )}

          {r.wishes?.map((w) => {
            const s = r.sessions.find((x) => x.name === w.name), l: Level = w.what === "write" ? "write" : w.what === "approve" || w.what === "pages" ? "all" : "work";
            return s && (
              <div key={`${w.name} ${w.what}`} className="sure" role="group" aria-label={t.wishOf(who, w.name)}>
                <b>{t.wishOf(who, w.name)}</b>
                <p>{t.levels[l]}. {t.levelText[l]}</p>
                <div className="flex justify-end gap-2"><Button disabled={busy} onClick={() => void run({ do: "wish_no", name: w.name, what: w.what })}>{t.wishNo}</Button><Button className="main" disabled={busy} onClick={() => give({ session: { name: s.name, cwd: s.cwd } }, s.name, s.free, l)}>{t.wishYes}</Button></div>
              </div>
            );
          })}
          {!!r.kept?.length && (
            <div className="sure" role="group" aria-label={t.kept}>
              <b>{t.kept}</b>
              {r.kept.map((k) => (
                <div key={k.at} className="flex items-start gap-3">
                  <span className="min-w-0 flex-1"><span className="cut block">{k.name}, {clock(k.at)}</span><small className="line-clamp-4 whitespace-pre-line [overflow-wrap:anywhere]" dir="auto">{k.what}</small></span>
                  <Button className="flex-none" onClick={() => void run({ do: "kept", at: k.at })}>{t.keptDone}</Button>
                </div>
              ))}
              <small>{t.keptText}</small>
            </div>
          )}
          <h3 className="label mt-4 px-1">{t.whatTheyCan}</h3>
          {sure && (
            <div className="sure" role="alertdialog" aria-label={sure.title}>
              <b>{sure.title}</b>
              <p>{sure.text}</p>
              <div className="flex justify-end gap-2"><Button autoFocus onClick={() => setSure(null)}>{t.cancel}</Button><Button className="danger" onClick={() => (sure.go(), setSure(null))}>{sure.yes}</Button>{sure.more?.map(([w, f]) => <Button key={w} className="danger" onClick={() => (f(), setSure(null))}>{w}</Button>)}</div>
            </div>
          )}
          {r.projects.filter((p) => r.sessions.some((s) => s.project === p)).map((p) => {
            const its = r.sessions.filter((s) => s.project === p), own = r.shares.find((s) => "project" in s.of && s.of.project.name === p);
            const starts = !!r.new_in?.includes(p);
            return (
              <div key={`p ${p}`}>
                <Row name={p} under={t.inProject(its.length)} level={levelOf(own?.can ?? [])} onPick={(l) => give({ project: { name: p } }, p, its.some((s) => s.free), l)} />
                {own?.can.includes("see") && (
                  <label className="setting ms-4">
                    <span className="flex flex-col"><span>{t.later}</span><small>{!own.knew ? t.laterOn : its.some((s) => !own.knew!.includes(s.name)) ? t.laterSome(its.filter((s) => !own.knew!.includes(s.name)).map((s) => s.name)) : t.laterText}</small></span>
                    <Switch.Root className="switch" aria-label={`${p}: ${t.later}`} checked={!own.knew} disabled={busy} onCheckedChange={(on) => void run({ do: "later", project: p, on })}><Switch.Thumb className="switch-thumb" /></Switch.Root>
                  </label>
                )}
                {own?.can.includes("write") && r.folders?.includes(p) && (
                  <label className="setting ms-4">
                    <span className="flex flex-col"><span>{t.mayStart}</span><small>{t.mayStartText}</small></span>
                    <Switch.Root className="switch" aria-label={`${p}: ${t.mayStart}`} checked={starts} disabled={busy} onCheckedChange={(on) => void run({ do: "new", project: p, on })}><Switch.Thumb className="switch-thumb" /></Switch.Root>
                  </label>
                )}
              </div>
            );
          })}
          {r.sessions.map((s) => {
            const own = r.shares.some((x) => "session" in x.of && x.of.session.name === s.name && x.of.session.cwd === s.cwd);
            return <Row key={s.name} name={s.name} under={r.full_until && !s.private ? t.fromFull : !own && s.can.length ? t.fromProject : undefined} level={s.private ? "private" : levelOf(s.can)} mayHide onPick={(l) => give({ session: { name: s.name, cwd: s.cwd } }, s.name, s.free, l)} />;
          })}

          <Theirs r={r} who={who} helper={state?.helper} busy={busy} run={run} />
          <div className="mt-4 flex flex-col gap-1 px-3">
            <span id="away">{t.awayName}</span>
            <div role="radiogroup" aria-labelledby="away" className="-ms-4 flex gap-1">
              {(["wait", "go"] as const).map((a) => <Button key={a} role="radio" aria-checked={r.away === a} onClick={() => void run({ do: "away", away: a })}>{a === "wait" ? t.awayWait : t.awayGo}</Button>)}
            </div>
            <small>{r.away === "go" ? t.awayGoText : t.awayWaitText}</small>
          </div>
          <label className="setting">
            <span className="flex flex-col"><span>{t.shareLimits}</span><small>{t.shareLimitsText}</small></span>
            <Switch.Root className="switch" aria-label={t.shareLimits} checked={!!r.limits} disabled={busy} onCheckedChange={(on) => void run({ do: "limits", on })}><Switch.Thumb className="switch-thumb" /></Switch.Root>
          </label>
          {(setup?.chatgpt || r.chatgpt) && <label className="setting">
            <span className="flex flex-col"><span>{t.shareChatgpt}</span><small>{t.shareChatgptText}</small></span>
            <Switch.Root className="switch" aria-label={t.shareChatgpt} checked={!!r.chatgpt} disabled={busy} onCheckedChange={(on) => void run({ do: "chatgpt", on })}><Switch.Thumb className="switch-thumb" /></Switch.Root>
          </label>}
          {r.guest && (
            <div className="setting">
              <span className="flex flex-col"><span>{t.full}</span><small>{r.full_until ? t.fullOn(clock(r.full_until)) : t.fullText}</small></span>
              <Button className={cn("flex-none", r.full_until && "soft")} disabled={!r.on} onClick={() => (r.full_until ? void run({ do: "full", hours: 0 }) : setSure({ title: t.fullSure, text: t.fullSureText(who), yes: t.hours(2), go: () => void run({ do: "full", hours: 2 }), more: [6, 12].map((h) => [t.hours(h), () => void run({ do: "full", hours: h })]) }))}>{r.full_until ? t.fullEnd : t.fullGo}</Button>
            </div>
          )}
          {r.guest && (
            <div className="setting">
              <span className="flex flex-col"><span>{t.trust}</span><small>{r.trust ? t.trustOn(r.trust.until ? clock(r.trust.until) : null) : t.trustText}</small></span>
              <Button className={cn("flex-none", r.trust && "soft")} aria-label={`${t.trust}: ${r.trust ? t.fullEnd : t.trustGo}`} disabled={!r.on || busy} onClick={() => (r.trust ? void run({ do: "trust", on: false }) : setSure({ title: t.trustSure(who), text: t.trustSureText(who), yes: t.trustHours, go: () => void run({ do: "trust", on: true, hours: 12 }), more: [[t.trustGood, () => void run({ do: "trust", on: true })]] }))}>{r.trust ? t.fullEnd : t.trustGo}</Button>
            </div>
          )}
        </>
      )}
    </div>
  );
}

function Row({ name, under, level, mayHide, onPick }: { name: string; under?: string; level: Level; mayHide?: boolean; onPick: (l: Level) => void }) {
  return (
    <div className="setting">
      <span className="flex min-w-0 flex-col"><span className="cut" dir="auto">{name}</span>{under && <small>{under}</small>}</span>
      <DropdownMenu.Root>
        <DropdownMenu.Trigger className="btn flex-none" aria-label={`${name}: ${t.levels[level]}`} data-level={level}>{t.levels[level]}<Icon i={ArrowDown01Icon} size={16} /></DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content align="end" sideOffset={4} collisionPadding={8} className="menu grows z-50 w-80">
            <DropdownMenu.RadioGroup value={level} onValueChange={(l) => onPick(l as Level)}>
              {(Object.keys(t.levels) as Level[]).filter((l) => mayHide || l !== "private").map((l) => (
                <DropdownMenu.RadioItem key={l} value={l} className="menu-item">
                  <span className="flex min-w-0 flex-1 flex-col"><span>{t.levels[l]}</span><small className="whitespace-normal">{t.levelText[l]}</small></span>
                  <DropdownMenu.ItemIndicator><Icon i={Tick02Icon} size={18} /></DropdownMenu.ItemIndicator>
                </DropdownMenu.RadioItem>
              ))}
            </DropdownMenu.RadioGroup>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
    </div>
  );
}

function LetIn({ words, busy, onYes, onNo }: { words: string; busy: boolean; onYes: (name: string) => void; onNo: () => void }) {
  const [name, setName] = useState("");
  return (
    <form className="sure" onSubmit={(e) => (e.preventDefault(), name.trim() && onYes(name.trim()))}>
      <b>{t.wantsIn}</b>
      <p>{t.wordsAsk}</p>
      <p className="four" dir="ltr">{words}</p>
      <input className="field" dir="auto" placeholder={t.guestName} aria-label={t.guestName} value={name} maxLength={40} onChange={(e) => setName(e.target.value)} />
      <div className="flex justify-end gap-2"><Button onClick={onNo}>{t.refuse}</Button><Button type="submit" className="main" disabled={busy || !name.trim()}>{t.letIn}</Button></div>
    </form>
  );
}

/** The other way round: somebody shares with you. */
function Join({ first }: { first?: boolean }) {
  const [had, setHad] = useState(invite);
  const [text, setText] = useState("");
  const good = /(^|[^0-9a-z])[0-9a-f]{64}($|[^0-9a-z])/i.test(text);
  const go = () => (keepInvite(text.trim()), goGuest(true));
  return (
    <div className="flex flex-col gap-2">
      <h3 className={cn("label px-1", !first && "mt-6")}>{t.remoteOther}</h3>
      {had ? (
        <div className="setting"><Button className="soft" onClick={() => goGuest(true)}><Icon i={UserMultiple02Icon} size={18} />{t.joinOpen}</Button><Button onClick={() => (keepInvite(null), setHad(null))}>{t.joinForget}</Button></div>
      ) : (
        <form className="flex flex-col gap-2 px-3" onSubmit={(e) => (e.preventDefault(), good && go())}>
          <p>{t.joinAbout}</p>
          <div className="flex gap-2"><input className="field min-w-0 flex-1" dir="ltr" spellCheck={false} placeholder="marigold-…" aria-label={t.invitation} value={text} onChange={(e) => setText(e.target.value)} /><Button type="submit" className="main" disabled={!good}>{t.joinGo}</Button></div>
          {text.trim() && !good && <small role="alert" className="text-danger">{t.joinBad}</small>}
        </form>
      )}
    </div>
  );
}
