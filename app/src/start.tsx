import { Cancel01Icon, Folder01Icon, Search01Icon } from "@hugeicons/core-free-icons";
import { Dialog } from "radix-ui";
import { useEffect, useMemo, useRef, useState } from "react";
import { bridge } from "./bridge";
import { t } from "./words";
import { baseName } from "./logic";
import { AIS, type Ai, type Past, type Row } from "./types";
import { aisHere, useSetup } from "./first";
import { FolderBrowser } from "./folders";
import { useBack } from "./motion";
import { Button, Icon, IconButton, searchFirst } from "./ui";

/** Start a session: a new one in a folder, or a past conversation again. Ctrl+Shift+N / Ctrl+Shift+R.
 *  `onStarted` gets its name, to show it. What was typed stays when starting fails. */
export function Start({ open, tab, onTab, onClose, onStarted, folder, rows }: { open: boolean; rows: Row[]; folder?: string | null; tab: "new" | "resume"; onTab: (t: "new" | "resume") => void; onClose: () => void; onStarted: (name: string) => void }) {
  const back = useBack(open);
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="shade" />
        <Dialog.Content className="dialog" aria-describedby={undefined} onCloseAutoFocus={back} onEscapeKeyDown={searchFirst} onOpenAutoFocus={(e) => { e.preventDefault(); (e.currentTarget as HTMLElement).querySelector<HTMLInputElement>("input:not([type=checkbox])")?.focus(); }}>
          <Dialog.Title className="sr-only">{tab === "new" ? t.newSession : t.resume}</Dialog.Title>
          <header className="flex items-center gap-2">
            <div role="tablist" aria-label={t.howToStart} className="flex flex-1 gap-5">
              {(["new", "resume"] as const).map((k) => <button key={k} type="button" role="tab" className="head-tab" aria-selected={tab === k} onClick={() => onTab(k)}>{k === "new" ? t.newSession : t.resumeTab}</button>)}
            </div>
            <Dialog.Close asChild><IconButton label={t.close} i={Cancel01Icon} /></Dialog.Close>
          </header>
          {tab === "new" ? <New onStarted={onStarted} at={folder ?? ""} rows={rows} /> : <Resume onStarted={onStarted} />}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

const short = (f: string) => f.replace(/^\/home\/[^/]+/, "~");
const same = (f: string) => short(f.trim().replace(/(.)\/+$/, "$1"));
const isPath = (q: string) => /^[~/]/.test(q.trim());

/** One list to choose from and one box: it finds a folder in the list, and takes any other path. */
function New({ onStarted, at, rows }: { onStarted: (name: string) => void; at: string; rows: Row[] }) {
  const [recent, setRecent] = useState<string[]>([]);
  const [other, setOther] = useState(at); // not one of the recent ones: from "New session here", or browsed to
  const [q, setQ] = useState("");
  const [chosen, setChosen] = useState(at);
  const [name, setName] = useState("");
  const [named, setNamed] = useState(false); // typed by you: no longer follows the folder
  const setup = useSetup();
  const [agent, setAgent] = useState<Ai>(() => AIS.find((a) => a === localStorage.getItem("agent")) ?? "claude"); // the one you chose last
  const ais = useMemo(() => aisHere(setup), [setup]);
  // The one you chose last can be gone. Only one of them here: that one, without a choice to make.
  useEffect(() => void (ais.length && setAgent((a) => (ais.includes(a) ? a : ais[0]!))), [ais]);
  const [latest, setLatest] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [browsing, setBrowsing] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  useEffect(() => {
    void bridge.folders().then((f) => setRecent(f.recent.length ? f.recent : ["~"]));
  }, []);
  const all = useMemo(() => [other, ...recent].filter((f, i, l) => f && l.findIndex((x) => same(x) === same(f)) === i), [other, recent]);
  const shown = useMemo(() => {
    const words = q.toLowerCase().split(/\s+/).filter(Boolean);
    if (!isPath(q)) return all.filter((f) => words.every((w) => short(f).toLowerCase().includes(w)));
    const under = all.filter((f) => same(f).startsWith(same(q)));
    return under.some((f) => same(f) === same(q)) ? under : [q.trim(), ...under];
  }, [all, q]);
  const folder = shown.find((f) => same(f) === same(chosen)) ?? shown[0] ?? "";
  useEffect(() => {
    list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  }, [folder]);
  useEffect(() => {
    if (named || !folder) return;
    let live = true;
    void bridge.suggestName(folder).then((n) => live && setName(n));
    return () => void (live = false);
  }, [folder, named]);
  const runs = (f: string) => rows.filter((r) => r.status !== "exited" && short(r.cwd) === same(f)).map((r) => r.name);
  // The newest conversation of a folder where one runs is that one's: going on with it too would write it twice.
  const here = folder ? runs(folder) : [];
  const start = async (make = false) => {
    if (busy || !name.trim() || !folder) return;
    setBusy(true);
    setError(null);
    try {
      if (make) await bridge.makeFolder(folder);
      onStarted(await bridge.startSession(name.trim(), folder, agent, null, latest && !here.length));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const pick = (f: string) => (setChosen(f), setError(null));
  const back = () => (setBrowsing(false), setTimeout(() => document.querySelector<HTMLElement>("[data-folder]")?.focus()));
  if (browsing) return <FolderBrowser at={folder} onPick={(f) => (setOther(f), setQ(""), pick(f), back())} onBack={back} />;
  const move = (e: React.KeyboardEvent) => {
    const by = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0, to = shown[shown.indexOf(folder) + by];
    if (by) (e.preventDefault(), to && pick(to));
  };
  return (
    <form className="mt-4 flex min-h-0 flex-col gap-4" onSubmit={(e) => (e.preventDefault(), void start())}>
      <div className="flex gap-2">
        <label className="field flex min-w-0 flex-1 items-center gap-2">
          <Icon i={Search01Icon} size={18} />
          <input className="min-w-0 flex-1 bg-transparent outline-none" data-folder data-search dir="auto" spellCheck={false} role="combobox" aria-expanded aria-controls="folder-choice" aria-activedescendant={folder ? `folder-${shown.indexOf(folder)}` : undefined} aria-label={t.folder} placeholder={t.findFolder} value={q} onChange={(e) => (setQ(e.target.value), isPath(e.target.value) ? pick(e.target.value) : setError(null))} onKeyDown={move} />
        </label>
        <Button className="soft" onClick={() => setBrowsing(true)}>{t.browse}</Button>
      </div>
      <ul ref={list} id="folder-choice" role="listbox" aria-label={t.folders} className="pick-folder scroller" style={{ height: Math.min(Math.max(all.length, 1), 6) * 42 - 2 }}>
        {shown.map((f, i) => {
          const path = same(f), at = path === "~" ? "" : path.slice(0, path.lastIndexOf("/")) || "/", open = runs(f);
          return (
            <li key={f} id={`folder-${i}`} role="option" aria-selected={f === folder} title={f} onMouseDown={(e) => e.preventDefault()} onClick={() => pick(f)} onDoubleClick={() => void start()}>
              <Icon i={Folder01Icon} size={18} />
              <span className="cut" dir="auto">{path === "~" ? t.home : baseName(path)}</span>
              <small className="cut flex-1" dir="ltr">{at}</small>
              {open.length > 0 && <small className="flex-none">{t.openThere(open)}</small>}
            </li>
          );
        })}
        {shown.length === 0 && <li className="none">{t.noFolder}</li>}
      </ul>
      <div className="flex flex-wrap items-center gap-3">
        <label className="field flex min-w-48 flex-1 items-center gap-3">
          <span className="text-dim">{t.name}</span>
          <input className="min-w-0 flex-1 bg-transparent outline-none" dir="auto" spellCheck={false} value={name} onChange={(e) => (setName(e.target.value), setNamed(true), setError(null))} />
        </label>
        {ais.length > 1 && <div role="radiogroup" aria-label={t.agent} className="either">
          {ais.map((a) => <Button key={a} role="radio" aria-checked={agent === a} onClick={() => (localStorage.setItem("agent", a), setAgent(a))}>{t.agents[a]}</Button>)}
        </div>}
      </div>
      <div className="flex min-h-10 items-center gap-4">
        {error ? <>
          <p role="alert" className="min-w-0 flex-1 text-danger [overflow-wrap:anywhere]">{error}</p>
          {/^Folder not found/.test(error) && <Button className="soft" disabled={busy} onClick={() => void start(true)}>{t.createFolder}</Button>}
        </> : agent === "chatgpt" && setup?.chatgpt_signed_in === false ? <p role="status" className="min-w-0 flex-1 text-dim">{t.signsInFirst}</p>
          : here.length > 0 ? <p role="status" className="min-w-0 flex-1 text-dim">{t.runsHere(here)}</p>
          : <label className="flex min-w-0 flex-1 items-center gap-3">
            <input type="checkbox" className="check" checked={latest} onChange={(e) => setLatest(e.target.checked)} />
            <span>{t.continueLatest}</span>
          </label>}
        <Button type="submit" className="main" disabled={busy || !name.trim() || !folder}>{busy ? t.starting : t.start}</Button>
      </div>
    </form>
  );
}

function Resume({ onStarted }: { onStarted: (name: string) => void }) {
  const [all, setAll] = useState<Past[] | null>(null);
  const [q, setQ] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const box = useRef<HTMLInputElement>(null);
  useEffect(() => void bridge.past().then(setAll), []);
  // Whose each one is, when there are both.
  const both = new Set((all ?? []).map((p) => p.agent)).size > 1;
  const shown = useMemo(() => {
    const words = q.toLowerCase().split(/\s+/).filter(Boolean);
    return (all ?? []).filter((p) => words.every((w) => `${p.title} ${p.project} ${p.cwd}`.toLowerCase().includes(w))).slice(0, 80);
  }, [all, q]);
  const open = async (p: Past) => {
    if (p.open_as) return onStarted(p.open_as);
    setBusy(p.id);
    setError(null);
    try {
      const name = await bridge.suggestName(p.cwd);
      onStarted(await bridge.startSession(name, p.cwd, p.agent, p.id, false));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };
  return (
    <div className="mt-4 flex min-h-0 flex-col gap-3">
      <label className="field flex items-center gap-2">
        <Icon i={Search01Icon} size={18} />
        <input ref={box} autoFocus className="flex-1 bg-transparent outline-none" placeholder={t.searchPast} data-search value={q} onChange={(e) => setQ(e.target.value)} aria-label={t.searchPast} />
      </label>
      {error && <p role="alert" className="text-danger">{error}</p>}
      <div className="scroller -mx-2 max-h-[46vh] overflow-y-auto">
        {all === null ? <p className="px-2 text-dim">{t.loadingPast}</p> : shown.length === 0 ? <p className="px-2 text-dim">{all.length ? t.findNothing : t.noPast}</p> : <ul aria-label={t.pastList}>{shown.map((p) => (
          <li key={p.id}><button type="button" className="past" disabled={busy !== null} onClick={() => void open(p)}>
            <span className="cut font-medium" dir="auto">{p.title}</span>
            <small className="flex gap-3"><span className="cut flex-1" dir="ltr">{short(p.cwd)}</span>{both && <span>{t.agents[p.agent]}</span>}{p.prompts !== null && <span>{t.prompts(p.prompts)}</span>}<span>{p.ago}</span></small>
            {(p.open_as || busy === p.id) && <small className="text-text">{busy === p.id ? t.starting : t.openAs(p.open_as!)}</small>}
          </button></li>
        ))}</ul>}
      </div>
    </div>
  );
}
