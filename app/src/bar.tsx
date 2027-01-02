import { ArrowDown01Icon } from "@hugeicons/core-free-icons";
import { useEffect, useRef, useState } from "react";
import { useSessions } from "./app";
import { bridge } from "./bridge";
import { Composer } from "./composer";
import { t } from "./words";
import { ordered } from "./arrange";
import { seen, since, statusLine, quiet, waitsFor } from "./logic";
import { Dots, Icon, State } from "./ui";
import { done, setVoiceNames, useStoppedWords, useVoice, useVoiceEvents, voice } from "./voice";

/** The small window on Ctrl+Alt+Space: say something to a session from any app.
 *  A hidden window still draws, so while it is hidden there is nothing in it. */
export function Bar() {
  const [shown, setShown] = useState(false);
  useEffect(() => bridge.onBar(setShown), []);
  useVoiceEvents();
  // Stopped here: the words come back here.
  useStoppedWords();
  return shown && <Shown />;
}

function Shown() {
  const data = useSessions();
  useEffect(() => setVoiceNames((data?.rows ?? []).map((r) => r.name)), [data]);
  const rows = ordered(data?.rows ?? [], data?.projects).filter((r) => r.status !== "exited" && r.agent !== "other");
  const [name, setName] = useState(() => localStorage.getItem("bar") ?? "");
  const [error, setError] = useState<string | null>(null);
  // The one from last time, or the first. Not another one while you type.
  const row = rows.find((r) => r.name === name);
  const started = useRef(false);
  const first = rows[0]?.name;
  useEffect(() => {
    if (row) started.current = true;
    else if (first && !started.current) setName(first);
  }, [row, first]);
  useEffect(() => {
    // Esc first stops listening (and throws it away), then closes the bar.
    const esc = (e: KeyboardEvent) => e.key === "Escape" && (voice().kind === "listening" ? void done(false) : void bridge.hideBar());
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, []);
  const heard = useVoice();
  if (!row) return <p className="barframe grid h-full place-items-center bg-panel px-6 text-center text-dim">{data?.error ?? (started.current ? t.barGone(name) : t.barNone)}</p>;
  return (
    <div className="barframe flex h-full flex-col justify-center gap-2 bg-panel px-3" data-busy={heard.kind === "listening" || heard.kind === "writing" || row.status === "working" || undefined}>
      <div className="flex items-center gap-2 ps-3" data-tauri-drag-region>
        <State status={seen(row)} others={!!waitsFor(row)} failed={row.failed} still={!!quiet(row, Date.now())} />
        <label className="relative flex min-w-0 items-center gap-1 rounded-lg px-1 font-semibold hover:bg-lift has-focus-visible:outline-2">
          <span className="cut" dir="auto">{row.name}</span><Icon i={ArrowDown01Icon} size={16} />
          <select aria-label={t.barSession} value={row.name} className="absolute inset-0 w-full bg-panel text-text opacity-0" onChange={(e) => (setName(e.target.value), localStorage.setItem("bar", e.target.value), setError(null))}>
            {rows.map((r) => <option key={r.name}>{r.name}</option>)}
          </select>
        </label>
        <small role="status" className="cut flex-1">
          {heard.kind === "listening" ? <b className="font-medium text-text">{heard.warming ? t.listeningWarming : heard.how === "hold" ? t.listeningHold : t.listeningClick}</b>
            : heard.kind === "writing" ? <span className="inline-flex items-center gap-2"><Dots />{heard.warming ? t.warming : t.writing}</span>
            : heard.kind === "error" ? <span className="text-danger">{heard.text}</span>
            : error ? <span className="text-danger">{error}</span>
            : <><bdi>{statusLine(row)}</bdi> · {since(row.since_ms, Date.now())}</>}
        </small>
      </div>
      <div className="dock m-0! w-full!"><Composer key={row.name} compact row={row} blocked={row.status === "waiting"} locked={data?.can_type === false} onError={setError} /></div>
    </div>
  );
}
