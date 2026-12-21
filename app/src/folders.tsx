import { Folder01Icon, FolderAddIcon } from "@hugeicons/core-free-icons";
import { useCallback, useEffect, useRef, useState } from "react";
import { bridge } from "./bridge";
import { shortPath } from "./logic";
import { t } from "./words";
import type { Listing } from "./types";
import { Button, Icon } from "./ui";

/** Look through the folders and make new ones. It takes the place of the form it was opened from; `at` is where it starts.
 *  Our own, not Windows' folder window: the folders are Linux ones, and that window shows them as \\\\wsl.localhost\\…, slowly. */
export function FolderBrowser({ at, onPick, onBack }: { at: string; onPick: (path: string) => void; onBack: () => void }) {
  const [now, setNow] = useState<Listing | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [making, setMaking] = useState<string | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const turn = useRef(0);
  const go = useCallback((path: string) => {
    const mine = ++turn.current;
    setError(null);
    setMaking(null);
    bridge.browse(path).then((l) => mine === turn.current && setNow(l), (e) => mine === turn.current && setError(String(e)));
  }, []);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => go(at.trim() || "~"), [go]);
  // The row that was pressed is gone: on to the first one here.
  useEffect(() => {
    if (now) (list.current!.querySelector<HTMLElement>("button") ?? list.current!).focus({ preventScroll: true });
    if (list.current) list.current.scrollTop = 0;
  }, [now]);
  // Esc goes one step back, before the dialog hears it.
  const esc = useRef(onBack);
  esc.current = making !== null ? () => (setMaking(null), setError(null), list.current?.focus()) : onBack;
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && (e.preventDefault(), e.stopPropagation(), esc.current());
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, []);
  if (!now) return <div className="mt-4 flex flex-col gap-4"><p role={error ? "alert" : "status"} className={error ? "text-danger" : "late text-dim"}>{error ?? t.loading}</p><div className="flex justify-end"><Button onClick={onBack}>{t.back}</Button></div></div>;
  const inside = (name: string) => (now.path === "/" ? "" : now.path) + "/" + name;
  // "~ / Projects / notes": each part takes you there.
  const parts = shortPath(now.path).split("/").filter(Boolean);
  const home = parts[0] === "~";
  const full = (n: number) => (home ? now.path.split("/").slice(0, 2 + n) : ["", ...parts.slice(0, n)]).join("/") || "/";
  const crumbs = home ? parts.map((name, i) => ({ name, path: full(i + 1) })) : [{ name: "/", path: "/" }, ...parts.map((name, i) => ({ name, path: full(i + 1) }))];
  const here = crumbs.at(-1)!.name === "~" ? t.home.toLowerCase() : crumbs.at(-1)!.name;
  const make = async () => {
    if (!making?.trim()) return;
    try {
      go(await bridge.makeFolder(inside(making.trim())));
    } catch (e) {
      setError(String(e));
    }
  };
  /** Up and Down walk the list, a letter goes to the next one that starts with it, Backspace goes up a folder. */
  const keys = (e: React.KeyboardEvent) => {
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const all = [...list.current!.querySelectorAll("button")], i = all.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Backspace" && crumbs.length > 1) return (e.preventDefault(), go(crumbs.at(-2)!.path));
    const to = e.key === "ArrowDown" ? all[i + 1] : e.key === "ArrowUp" ? all[i - 1] : e.key === "Home" ? all[0] : e.key === "End" ? all.at(-1)
      : e.key.length === 1 && e.key !== " " ? [...all.slice(i + 1), ...all.slice(0, i + 1)].find((b) => b.textContent!.toLowerCase().startsWith(e.key.toLowerCase())) : undefined;
    if (to) (e.preventDefault(), to.focus());
  };
  return (
    <div className="mt-4 flex min-h-0 flex-col gap-3">
      <div className="flex items-start gap-2">
        <nav className="crumbs" aria-label={t.whereYouAre} dir="ltr">
          {crumbs.map((c, i) => <button key={c.path} type="button" aria-current={i === crumbs.length - 1 ? "location" : undefined} aria-label={c.name === "~" ? t.home : undefined} onClick={() => go(c.path)}>{c.name}</button>)}
        </nav>
        <Button className="soft" onClick={() => (setError(null), setMaking(""))}><Icon i={FolderAddIcon} size={18} />{t.newFolder}</Button>
      </div>
      {making !== null && (
        <form className="enter flex gap-2" onSubmit={(e) => (e.preventDefault(), e.stopPropagation(), void make())}>
          <input className="field min-w-0 flex-1" autoFocus dir="auto" spellCheck={false} aria-label={t.newFolderName} placeholder={t.newFolderName} value={making} onChange={(e) => (setMaking(e.target.value), setError(null))} />
          <Button type="submit" className="soft" disabled={!making.trim()}>{t.create}</Button>
        </form>
      )}
      {error && <p role="alert" className="text-danger">{error}</p>}
      <div ref={list} role="group" tabIndex={-1} aria-label={t.foldersIn(here)} className="folder-list scroller" onKeyDown={keys}>
        {now.folders.map((f) => <button key={f} type="button" onClick={() => go(inside(f))}><Icon i={Folder01Icon} size={18} /><span className="cut" dir="auto">{f}</span></button>)}
        {now.folders.length === 0 && <p className="px-3 py-2 text-dim">{t.noFoldersIn}</p>}
        {now.more > 0 && <p className="px-3 py-2 text-dim">{t.moreFolders(now.more)}</p>}
      </div>
      <div className="flex justify-end gap-2">
        <Button onClick={onBack}>{t.back}</Button>
        <Button className="main min-w-0" onClick={() => onPick(now.path)}><span className="cut" dir="auto">{t.useFolder(here)}</span></Button>
      </div>
    </div>
  );
}

/** A path to type, with the way to look for it. */
export function FolderField({ label, value, onChange, onBrowse, describedBy }: { label: string; value: string; onChange: (path: string) => void; onBrowse: () => void; describedBy?: string }) {
  return (
    <div className="flex items-end gap-2">
      <label className="flex min-w-0 flex-1 flex-col gap-2">
        <span className="label">{label}</span>
        <input className="field" data-folder dir="ltr" spellCheck={false} value={value} placeholder="~/Projects/…" aria-describedby={describedBy} onChange={(e) => onChange(e.target.value)} />
      </label>
      <Button className="soft" onClick={onBrowse}>{t.browse}</Button>
    </div>
  );
}
