import { Cancel01Icon, Folder01Icon, PinIcon, Search01Icon } from "@hugeicons/core-free-icons";
import { Dialog } from "radix-ui";
import { useEffect, useMemo, useRef, useState } from "react";
import { bridge } from "./bridge";
import { t } from "./words";
import type { Folders, Past, Row } from "./types";
import { useSetup } from "./first";
import { FolderBrowser, FolderField } from "./folders";
import { useBack } from "./motion";
import { Button, Icon, IconButton, cn, searchFirst } from "./ui";

/** Start a session: a new one in a folder, or a past conversation again. Ctrl+Shift+N / Ctrl+Shift+R.
 *  `onStarted` gets its name, to show it. What was typed stays when starting fails. */
export function Start({ open, tab, onTab, onClose, onStarted, folder, rows }: { open: boolean; rows: Row[]; folder?: string | null; tab: "new" | "resume"; onTab: (t: "new" | "resume") => void; onClose: () => void; onStarted: (name: string) => void }) {
  const back = useBack(open);
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="shade" />
        <Dialog.Content className="dialog" aria-describedby={undefined} onCloseAutoFocus={back} onEscapeKeyDown={searchFirst} onOpenAutoFocus={(e) => { e.preventDefault(); (e.currentTarget as HTMLElement).querySelector<HTMLInputElement>("input:not([type=checkbox])")?.focus(); }}>
          <header className="flex items-center gap-2">
            <Dialog.Title className="flex-1">{tab === "new" ? t.newSession : t.resume}</Dialog.Title>
            <Dialog.Close asChild><IconButton label={t.close} i={Cancel01Icon} /></Dialog.Close>
          </header>
          <div role="tablist" aria-label={t.howToStart} className="mt-3 flex gap-1">
            <Button role="tab" aria-selected={tab === "new"} onClick={() => onTab("new")}>{t.newTab}</Button>
            <Button role="tab" aria-selected={tab === "resume"} onClick={() => onTab("resume")}>{t.resumeTab}</Button>
          </div>
          {tab === "new" ? <New onStarted={onStarted} at={folder ?? ""} rows={rows} /> : <Resume onStarted={onStarted} />}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

const short = (f: string) => f.replace(/^\/home\/[^/]+/, "~");

function New({ onStarted, at, rows }: { onStarted: (name: string) => void; at: string; rows: Row[] }) {
  const [folders, setFolders] = useState<Folders | null>(null);
  const [folder, setFolder] = useState(at);
  const [name, setName] = useState("");
  const [named, setNamed] = useState(false); // typed by you: no longer follows the folder
  const setup = useSetup();
  const [agent, setAgent] = useState<"claude" | "gemini">("claude");
  const [latest, setLatest] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [browsing, setBrowsing] = useState(false);
  useEffect(() => {
    void bridge.folders().then((f) => {
      setFolders(f);
      setFolder((now) => now || f.pinned[0] || f.recent[0] || "~");
    });
  }, []);
  useEffect(() => {
    if (named || !folder.trim()) return;
    let live = true;
    void bridge.suggestName(folder).then((n) => live && setName(n));
    return () => void (live = false);
  }, [folder, named]);
  // The newest conversation of a folder where one runs is that one's: going on with it too would write it twice.
  const here = rows.filter((r) => r.status !== "exited" && short(r.cwd) === short(folder.trim().replace(/(.)\/+$/, "$1"))).map((r) => r.name);
  const start = async (make = false) => {
    setBusy(true);
    setError(null);
    try {
      if (make) await bridge.makeFolder(folder.trim());
      onStarted(await bridge.startSession(name.trim(), folder.trim(), agent, null, latest && agent === "claude" && !here.length));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const pick = (f: string) => (setFolder(f), setError(null));
  const back = () => (setBrowsing(false), setTimeout(() => document.querySelector<HTMLElement>("[data-folder]")?.focus()));
  if (browsing) return <FolderBrowser at={folder} onPick={(f) => (pick(f), back())} onBack={back} />;
  return (
    <form className="mt-4 flex flex-col gap-4" onSubmit={(e) => (e.preventDefault(), void start())}>
      {setup?.gemini && <fieldset className="flex flex-col gap-2">
        <legend className="label">{t.agent}</legend>
        <div role="radiogroup" aria-label={t.agent} className="flex gap-1">
          {(["claude", "gemini"] as const).map((a) => <Button key={a} role="radio" aria-checked={agent === a} aria-pressed={agent === a} onClick={() => setAgent(a)}>{t.agents[a]}</Button>)}
        </div>
      </fieldset>}
      <FolderField label={t.folder} value={folder} onChange={pick} onBrowse={() => setBrowsing(true)} />
      {folders && (folders.pinned.length > 0 || folders.recent.length > 0) && (
        <div className="flex flex-wrap gap-1" aria-label={t.folders} role="group">
          {[...folders.pinned.map((f) => [f, true] as const), ...folders.recent.map((f) => [f, false] as const)].map(([f, pinned]) => (
            <button key={f} type="button" className={cn("chip", folder === f && "on")} aria-pressed={folder === f} title={f} onClick={() => pick(f)}>
              <Icon i={pinned ? PinIcon : Folder01Icon} size={16} /><span className="cut" dir="ltr">{short(f)}</span>
            </button>
          ))}
        </div>
      )}
      <label className="flex flex-col gap-2">
        <span className="label">{t.name}</span>
        <input className="field" dir="auto" spellCheck={false} value={name} onChange={(e) => (setName(e.target.value), setNamed(true), setError(null))} />
      </label>
      {here.length > 0 && <p role="status" className="note">{t.runsHere(here)}</p>}
      {agent === "claude" && !here.length && (
        <label className="flex items-center gap-3">
          <input type="checkbox" className="check" checked={latest} onChange={(e) => setLatest(e.target.checked)} />
          <span>{t.continueLatest}</span>
        </label>
      )}
      {error && (
        <div className="flex items-center gap-3">
          <p role="alert" className="min-w-0 flex-1 text-danger [overflow-wrap:anywhere]">{error}</p>
          {/^Folder not found/.test(error) && <Button className="soft" disabled={busy} onClick={() => void start(true)}>{t.createFolder}</Button>}
        </div>
      )}
      <div className="flex justify-end gap-2">
        <Dialog.Close asChild><Button>{t.cancel}</Button></Dialog.Close>
        <Button type="submit" className="main" disabled={busy || !name.trim() || !folder.trim()}>{busy ? t.starting : t.start}</Button>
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
      onStarted(await bridge.startSession(name, p.cwd, "claude", p.id, false));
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
            <small className="flex gap-3"><span className="cut flex-1" dir="ltr">{short(p.cwd)}</span>{p.prompts !== null && <span>{t.prompts(p.prompts)}</span>}<span>{p.ago}</span></small>
            {(p.open_as || busy === p.id) && <small className="text-text">{busy === p.id ? t.starting : t.openAs(p.open_as!)}</small>}
          </button></li>
        ))}</ul>}
      </div>
    </div>
  );
}
