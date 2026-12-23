import { Switch } from "radix-ui";
import { useEffect, useState } from "react";
import { line as wire } from "./bridge";
import type { Lent, Tried } from "./remote";
import { t } from "./words";
import { Button, Dots } from "./ui";

/** How this computer helps. It changes by itself: a job begins, another project is asked for. */
export function useLent(connected: boolean): Lent | null {
  const [l, setL] = useState<Lent | null>(null);
  useEffect(() => {
    let live = true;
    const look = () => void wire.lend("state").then((s) => live && setL(s as Lent), () => {});
    look();
    const off = wire.onLend(look), i = setInterval(look, 2000);
    return () => ((live = false), off(), clearInterval(i));
  }, [connected]);
  return l;
}

/** The guest's own page about their computer. The owner sees none of it but whether it helps, and with how much. */
export function LendPage({ lent }: { lent: Lent | null }) {
  const [error, setError] = useState<string | null>(null), [busy, setBusy] = useState(false);
  const [tried, setTried] = useState<Tried | null>(null), [open, setOpen] = useState(false);
  const say = async (what: unknown) => {
    setBusy(true);
    setError(null);
    try { return await wire.lend(what); } catch (e) { setError(String(e)); return null; } finally { setBusy(false); }
  };
  if (!lent) return <div className="p-8"><Dots /></div>;
  const { set, runs, last } = lent, ready = !set.apart || lent.tested;
  const limits = (x: Partial<Lent["set"]>) => { const { cores, memory_gb, disk_gb, minutes, charging, gaming } = { ...set, ...x }; void say({ limits: { cores, memory_gb, disk_gb, minutes, charging, gaming } }); };
  const until = set.until ? new Date(set.until * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : null;
  return (
    <div className="scroller h-full overflow-y-auto"><div className="mx-auto flex max-w-2xl flex-col gap-2 p-8">
      <h1>{t.lendTitle}</h1>
      <p className="text-dim">{t.lendAbout}</p>
      {error && <p role="alert" className="text-danger [overflow-wrap:anywhere]">{error}</p>}
      {lent.asked.map((p) => (
        <div key={p} className="sure" role="group" aria-label={t.lendWants(p)}>
          <b>{t.lendWants(p)}</b><p>{t.lendWantsText}</p>
          <div className="flex justify-end gap-2"><Button disabled={busy} onClick={() => void say({ project: { name: p, on: false } })}>{t.wishNo}</Button><Button className="main" disabled={busy} onClick={() => void say({ project: { name: p, on: true } })}>{t.wishYes}</Button></div>
        </div>
      ))}
      {runs ? (
        <div className="sure" role="group" aria-label={t.lendRuns}>
          <div className="flex items-start gap-3"><span className="min-w-0 flex-1"><b className="block [overflow-wrap:anywhere]" dir="ltr">{runs.command}</b><small>{t.lendBy(runs.by, runs.project, Math.max(0, Math.round(Date.now() / 1000 - runs.since)))}</small></span><Button className="danger flex-none" onClick={() => void say({ stop: {} })}>{t.lendStop}</Button></div>
          <pre className="scroller max-h-52 overflow-auto text-[12px]" dir="ltr" tabIndex={0}>{runs.out || "…"}</pre>
        </div>
      ) : last && <p className="px-3 text-dim [overflow-wrap:anywhere]">{t.lendLast(last.command, last.project, last.code === null ? (last.why ?? "") : last.code === 0 ? t.lendGood : t.lendCode(last.code))}</p>}

      <div className="setting"><span className="flex flex-col"><span>{t.lendApart}</span><small>{!set.apart ? t.lendOpenOn : lent.tested ? t.lendTested : t.lendNotTested}</small></span>
        {set.apart ? <Button className={lent.tested ? "flex-none" : "soft flex-none"} disabled={busy} onClick={() => void say("test").then((r) => setTried(r as Tried | null))}>{busy ? <Dots /> : t.lendTest}</Button> : <Button className="soft flex-none" disabled={busy} onClick={() => void say({ apart: { on: true } })}>{t.lendApartOn}</Button>}</div>
      {tried && set.apart && (
        <div className="sure" role="status">
          <b>{tried.held ? t.lendHeld(tried.tries.length) : t.lendNotHeld}</b>
          <ul>{tried.tries.map((x) => <li key={x.what} className={x.held ? "text-dim" : "font-medium text-danger"}>{x.held ? t.lendTryHeld(x.what) : t.lendTryOpen(x.what)}</li>)}</ul>
          <small>{t.lendTestText}</small>
        </div>
      )}
      <div className="setting"><span id="lend-on" className="flex flex-col"><span>{t.lendSwitch}</span><small>{lent.on ? (until ? t.sharingOn(until) : t.lendForGood) : ready ? t.lendNow : t.lendTestFirst}</small></span>
        <div role="radiogroup" aria-labelledby="lend-on" className="flex flex-none gap-1">
          <Button role="radio" aria-checked={!lent.on} disabled={busy} onClick={() => void say({ off: {} })}>{t.off}</Button>
          <Button role="radio" aria-checked={lent.on && !!until} disabled={busy || !ready} onClick={() => void say({ on: { hours: 8 } })}>{t.hours(8)}</Button>
          <Button role="radio" aria-checked={lent.on && !until} disabled={busy || !ready} onClick={() => void say({ on: { hours: null } })}>{t.forGood}</Button>
        </div></div>

      <h2 className="label mt-4 px-1">{t.lendProjects}</h2>
      {set.projects.length === 0 && <p className="px-3 text-dim">{t.lendNoProjects}</p>}
      {set.projects.map((p) => <div key={p} className="setting"><span className="cut" dir="auto">{p}</span><Button aria-label={`${t.guestRemove} ${p}`} disabled={busy} onClick={() => void say({ project: { name: p, on: false } })}>{t.guestRemove}</Button></div>)}

      <h2 className="label mt-4 px-1">{t.lendLimits}</h2>
      {([["cores", t.lendCores, 256], ["memory_gb", t.lendMemory, 512], ["disk_gb", t.lendDisk, 500], ["minutes", t.lendMinutes, 1440]] as const).map(([k, label, max]) => <Much key={`${k} ${set[k]}`} label={label} value={set[k]} max={max} onSet={(n) => limits({ [k]: n })} />)}
      {([["charging", t.lendCharging], ["gaming", t.lendGaming]] as const).map(([k, label]) => (
        <label key={k} className="setting"><span>{label}</span><Switch.Root className="switch" aria-label={label} checked={set[k]} disabled={busy} onCheckedChange={(on) => limits({ [k]: on })}><Switch.Thumb className="switch-thumb" /></Switch.Root></label>
      ))}
      <p className="px-3 text-dim [overflow-wrap:anywhere]">{t.lendLog(lent.log)}</p>
      {set.apart && (open ? (
        <div className="sure" role="alertdialog" aria-label={t.lendOpenSure}><b>{t.lendOpenSure}</b><p>{t.lendOpenText}</p>
          <div className="flex justify-end gap-2"><Button autoFocus onClick={() => setOpen(false)}>{t.cancel}</Button><Button className="danger" onClick={() => (setOpen(false), setTried(null), void say({ apart: { on: false, sure: true } }))}>{t.lendOpenYes}</Button></div></div>
      ) : <Button className="self-start" onClick={() => setOpen(true)}>{t.lendOpen}</Button>)}
    </div></div>
  );
}

/** Taken when it is left, or with Enter. */
function Much({ label, value, max, onSet }: { label: string; value: number; max: number; onSet: (n: number) => void }) {
  const [text, setText] = useState(`${value}`);
  const take = () => { const n = Math.round(Number(text)); if (n >= 1 && n <= max) n !== value && onSet(n); else setText(`${value}`); };
  return <label className="setting"><span>{label}</span><input className="field w-24 text-end" inputMode="numeric" dir="ltr" aria-label={label} value={text} onChange={(e) => setText(e.target.value)} onBlur={take} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} /></label>;
}
