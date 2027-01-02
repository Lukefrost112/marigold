import { Cancel01Icon, RefreshIcon, Search01Icon, Settings02Icon, SparklesIcon, UserMultiple02Icon } from "@hugeicons/core-free-icons";
import { Dialog, Switch } from "radix-ui";
import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { reopen } from "./drafts";
import { bridge } from "./bridge";
import { play } from "./sounds";
import { setHooks, useSetup } from "./first";
import { RemotePage } from "./share";
import { t } from "./words";
import type { SkillGroup, Skills } from "./types";
import { useBack } from "./motion";
import { Button, Icon, IconButton, cn, searchFirst } from "./ui";

// ---------------------------------------------------------------------------
// General settings: kept in this window (localStorage), applied at once. No Save button.
// ---------------------------------------------------------------------------

export interface Prefs { theme: "system" | "light" | "dark"; size: 90 | 100 | 110 | 125; limits: boolean; updates: boolean; sounds: boolean; notify: boolean; notifyDone: boolean; notifyText: boolean }
const KEY = "marigold-prefs";
// What it was called before 0.1.4: moved once.
const OLD = "omni-prefs", old = localStorage.getItem(OLD);
if (old && !localStorage.getItem(KEY)) localStorage.setItem(KEY, old);
localStorage.removeItem(OLD);
const DEFAULT: Prefs = { theme: "system", size: 100, limits: true, updates: true, sounds: true, notify: true, notifyDone: true, notifyText: true };
let prefs: Prefs = (() => {
  try {
    return { ...DEFAULT, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
  } catch {
    return DEFAULT;
  }
})();
const listeners = new Set<() => void>();

function apply(p: Prefs) {
  const root = document.documentElement;
  if (p.theme === "system") delete root.dataset.theme;
  else root.dataset.theme = p.theme;
  root.style.zoom = p.size === 100 ? "" : String(p.size / 100);
  root.style.setProperty("--size", String(p.size / 100));
  window.dispatchEvent(new Event("marigold-theme"));
}
apply(prefs);

export function setPrefs(change: Partial<Prefs>) {
  prefs = { ...prefs, ...change };
  localStorage.setItem(KEY, JSON.stringify(prefs));
  apply(prefs);
  listeners.forEach((f) => f());
}
export const prefsNow = () => prefs;
/** Another window of Marigold's changed them. */
export function rereadPrefs(key: string | null) {
  if (key === KEY) setPrefs(JSON.parse(localStorage.getItem(KEY) ?? "{}"));
}
export const usePrefs = () => useSyncExternalStore((f) => (listeners.add(f), () => void listeners.delete(f)), () => prefs);

// ---------------------------------------------------------------------------
// The window: General and Skills. Ctrl+, opens it.
// ---------------------------------------------------------------------------

export type SettingsPage = "general" | "skills" | "remote";

export function Settings({ open, page, onPage, onClose }: { open: boolean; page: SettingsPage; onPage: (p: SettingsPage) => void; onClose: () => void }) {
  const back = useBack(open);
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="shade" />
        <Dialog.Content className="dialog settings" aria-describedby={undefined} onCloseAutoFocus={back} onEscapeKeyDown={searchFirst}>
          <nav className="settings-nav" aria-label={t.settings}>
            <Dialog.Title className="px-3 pb-3">{t.settings}</Dialog.Title>
            <button type="button" className="settings-tab" aria-current={page === "general" || undefined} onClick={() => onPage("general")}><Icon i={Settings02Icon} size={18} />{t.general}</button>
            <button type="button" className="settings-tab" aria-current={page === "skills" || undefined} onClick={() => onPage("skills")}><Icon i={SparklesIcon} size={18} />{t.skills}</button>
            <button type="button" className="settings-tab" aria-current={page === "remote" || undefined} onClick={() => onPage("remote")}><Icon i={UserMultiple02Icon} size={18} />{t.remote}</button>
          </nav>
          {/* Outside the page that scrolls, or it went up with it. */}
          <Dialog.Close asChild><IconButton className="settings-close" label={t.close} i={Cancel01Icon} /></Dialog.Close>
          <div className="settings-page">
            {page === "general" ? <General /> : page === "remote" ? <RemotePage /> : <SkillsPage />}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function Choice<T extends string | number>({ label, value, options, onChange }: { label: string; value: T; options: readonly (readonly [T, string])[]; onChange: (v: T) => void }) {
  return (
    <div className="setting">
      <span id={`l-${label}`}>{label}</span>
      <div role="radiogroup" aria-labelledby={`l-${label}`} className="flex gap-1">
        {options.map(([v, name]) => <Button key={String(v)} role="radio" aria-checked={value === v} onClick={() => onChange(v)}>{name}</Button>)}
      </div>
    </div>
  );
}

function Toggle({ label, hint, on, disabled, onChange }: { label: string; hint?: string; on: boolean; disabled?: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="setting">
      <span className="flex min-w-0 flex-col"><span dir="auto">{label}</span>{hint && <small className="clamp-2" dir="auto">{hint}</small>}</span>
      <Switch.Root className="switch" aria-label={label} checked={on} disabled={disabled} onCheckedChange={onChange}><Switch.Thumb className="switch-thumb" /></Switch.Root>
    </label>
  );
}

function General() {
  const p = usePrefs();
  const setup = useSetup();
  const [failed, setFailed] = useState<string | null>(null);
  // What this machine has something to show for.
  const [has, setHas] = useState({ limits: true });
  useEffect(() => void bridge.limits().then((l) => setHas({ limits: !!(l.claude || l.gemini || l.chatgpt) })).catch(() => {}), []);
  return (
    <div className="flex flex-col gap-2">
      <h3 className="label px-1">{t.looks}</h3>
      <Choice label={t.theme} value={p.theme} options={[["system", t.themeSystem], ["light", t.themeLight], ["dark", t.themeDark]]} onChange={(theme) => setPrefs({ theme })} />
      <Choice label={t.size} value={p.size} options={[[90, "90%"], [100, "100%"], [110, "110%"], [125, "125%"]]} onChange={(size) => setPrefs({ size })} />
      <Toggle label={t.sounds} hint={t.soundsHint} on={p.sounds} onChange={(sounds) => (setPrefs({ sounds }), void play("sent"))} />
      <Toggle label={t.notifications} hint={t.notificationsHint} on={p.notify} onChange={(notify) => setPrefs({ notify })} />
      {p.notify && <Toggle label={t.notifyDone} hint={t.notifyDoneHint} on={p.notifyDone} onChange={(notifyDone) => setPrefs({ notifyDone })} />}
      {p.notify && <Toggle label={t.notifyText} hint={t.notifyTextHint} on={p.notifyText} onChange={(notifyText) => setPrefs({ notifyText })} />}
      <h3 className="label mt-4 px-1">{t.sidebar}</h3>
      <Toggle label={t.limitsName} hint={has.limits ? t.limitsHint : setup && !setup.claude && setup.gemini ? t.limitsHowGemini : setup && !setup.claude && setup.chatgpt ? t.limitsHowChatgpt : t.limitsHow} on={p.limits} onChange={(limits) => setPrefs({ limits })} />
      {setup && <><h3 className="label mt-4 px-1">{t.claudeCode}</h3><Toggle label={t.hooksName} hint={failed ?? (setup.chatgpt_asks ? t.hooksAllow : t.hooksHint)} on={setup.hooks} onChange={(on) => (setFailed(null), void setHooks(on).catch((e) => setFailed(String(e))))} /></>}
      <UpdateSetting />
      <h3 className="label mt-4 px-1">{t.keysHeading}</h3>
      <dl className="keys">
        {t.keyList.map(([k, what]) => <div key={k}><dt><kbd dir="ltr">{k}</kbd></dt><dd>{what}</dd></div>)}
      </dl>
    </div>
  );
}

// ---------------------------------------------------------------------------
// A newer Marigold: looked for soon after the window opens and every three hours, installed, and there when the window
// opens the next time. It never closes the window by itself: somebody may be writing in it.
// ---------------------------------------------------------------------------

let update: { own: string; ready: string | null; busy: boolean; failed: string | null } = { own: "", ready: null, busy: false, failed: null };
const updated = new Set<() => void>();
const setUpdate = (change: Partial<typeof update>) => ((update = { ...update, ...change }), updated.forEach((f) => f()));
const useUpdate = () => useSyncExternalStore((f) => (updated.add(f), () => void updated.delete(f)), () => update);
async function look(get: boolean) {
  if (update.busy) return;
  setUpdate({ busy: get, failed: null });
  try {
    setUpdate(await bridge.update(get));
  } catch (e) {
    setUpdate({ failed: String(e) });
  } finally {
    setUpdate({ busy: false });
  }
}

/** For as long as the window is open, whatever it shows. */
export function useUpdates() {
  const { updates } = usePrefs();
  useEffect(() => void look(false), []);
  useEffect(() => {
    if (!updates) return;
    const soon = setTimeout(() => void look(true), 20_000), often = setInterval(() => void look(true), 3 * 3600_000);
    return () => (clearTimeout(soon), clearInterval(often));
  }, [updates]);
}

/** At the bottom of the sidebar, only when there is one. Without a connection nothing is said here: Settings says it. */
export function UpdateLine() {
  const { ready } = useUpdate();
  return ready ? <Button className="justify-start" onClick={() => void reopen()}><Icon i={RefreshIcon} size={18} /><span className="cut">{t.updateReady(ready)}</span></Button> : null;
}

function UpdateSetting() {
  const p = usePrefs(), u = useUpdate();
  const [looked, setLooked] = useState(false);
  return (
    <>
      <h3 className="label mt-4 px-1">{t.updates}</h3>
      <Toggle label={t.updatesName} hint={t.updatesHint} on={p.updates} onChange={(updates) => setPrefs({ updates })} />
      <div className="setting">
        <span className="flex min-w-0 flex-col" role="status"><span>{t.version(u.own)}</span><small className="clamp-2">{u.busy ? t.updateBusy : u.failed ? t.updateFailed(u.failed) : u.ready ? t.updateReady(u.ready) : looked ? t.updateNone : null}</small></span>
        {u.ready ? <Button onClick={() => void reopen()}>{t.reopen}</Button> : <Button disabled={u.busy} onClick={() => void look(true).then(() => setLooked(true))}>{t.updateLook}</Button>}
      </div>
    </>
  );
}

function SkillsPage() {
  const [data, setData] = useState<Skills | null>(null);
  const [q, setQ] = useState("");
  const [onlyOff, setOnlyOff] = useState(false);
  const [error, setError] = useState<{ at: string; text: string } | null>(null);
  useEffect(() => void bridge.skills().then(setData), []);
  const groups = useMemo(() => {
    const words = q.toLowerCase().split(/\s+/).filter(Boolean);
    return (data?.groups ?? []).map((g) => ({
      ...g,
      skills: g.skills.filter((s) => (!onlyOff || !s.on) && words.every((w) => `${s.name} ${s.description} ${g.title}`.toLowerCase().includes(w))),
    })).filter((g) => g.skills.length > 0 || (!q && !onlyOff && g.plugin));
  }, [data, q, onlyOff]);
  const off = data?.groups.reduce((n, g) => n + g.skills.filter((s) => !s.on).length, 0) ?? 0;
  const total = data?.groups.reduce((n, g) => n + g.skills.length, 0) ?? 0;
  // Switches being written: each waits for its own write (the host does one at a time, in order).
  const [writing, setWriting] = useState<ReadonlySet<string>>(new Set());
  const flip = async (at: string, on: boolean, change: () => Promise<void>, local: (s: Skills, on: boolean) => Skills) => {
    setError(null);
    setWriting((w) => new Set(w).add(at));
    setData((d) => d && local(d, on)); // At once; only this switch goes back if writing fails.
    try {
      await change();
    } catch (e) {
      setData((d) => d && local(d, !on));
      setError({ at, text: String(e) });
    } finally {
      setWriting((w) => ((w = new Set(w)), (w as Set<string>).delete(at), w));
    }
  };
  const setSkill = (g: SkillGroup, name: string, on: boolean) => flip(name, on, () => bridge.setSkill(name, on), (d, on) => ({ ...d, groups: d.groups.map((x) => (x.title !== g.title ? x : { ...x, skills: x.skills.map((s) => (s.name === name ? { ...s, on } : s)) })) }));
  const setPlugin = (g: SkillGroup, on: boolean) => flip(g.plugin!, on, () => bridge.setPlugin(g.plugin!, on), (d, on) => ({ ...d, groups: d.groups.map((x) => (x.plugin !== g.plugin ? x : { ...x, on, skills: x.skills.map((s) => ({ ...s, on })) })) }));
  if (!data) return <p className="text-dim">{t.loadingSkills}</p>;
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <p className="text-dim">{t.skillsAbout(total, off)}</p>
      {data.problem && <p role="alert" className="text-danger">{t.skillsLocked(data.problem)}</p>}
      <div className="flex items-center gap-2">
        <label className="field flex flex-1 items-center gap-2">
          <Icon i={Search01Icon} size={18} />
          <input autoFocus className="flex-1 bg-transparent outline-none" placeholder={t.searchSkills} aria-label={t.searchSkills} value={q} data-search onChange={(e) => setQ(e.target.value)} />
        </label>
        <Button aria-pressed={onlyOff} onClick={() => setOnlyOff((o) => !o)}>{t.onlyOff}</Button>
      </div>
      {!q && !onlyOff && groups.length > 2 && (
        <div className="flex flex-wrap gap-1" role="group" aria-label={t.jumpTo}>
          {groups.map((g) => <button key={g.title} type="button" className="chip" onClick={() => document.getElementById(`g-${g.title}`)?.scrollIntoView({ block: "start" })}>{g.title}<small>{g.skills.length}</small></button>)}
        </div>
      )}
      <div className="scroller -mx-2 min-h-0 flex-1 overflow-y-auto px-2">
        {groups.length === 0 && <p className="text-dim">{t.findNothing}</p>}
        {groups.map((g) => (
          <section key={g.title} id={`g-${g.title}`} aria-label={g.title} className="skill-group">
            <header>
              <h3 dir="auto">{g.title}</h3>
              <small>{g.kind === "synced" ? t.syncedNote : g.kind === "gemini" ? t.geminiNote : g.kind === "chatgpt" ? t.chatgptNote : g.kind === "plugin" ? t.pluginNote : t.yoursNote}</small>
              {g.plugin && <Switch.Root className="switch" aria-label={t.pluginSwitch(g.title)} checked={g.on} disabled={!!data.problem || writing.has(g.plugin)} onCheckedChange={(on) => void setPlugin(g, on)}><Switch.Thumb className="switch-thumb" /></Switch.Root>}
            </header>
            {error && error.at === g.plugin && <p role="alert" className="text-danger">{error.text}</p>}
            <ul>
              {g.skills.map((s) => (
                <li key={s.name}>
                  {s.switch
                    ? <Toggle label={s.name} hint={s.description} on={s.on} disabled={!!data.problem || writing.has(s.name)} onChange={(on) => void setSkill(g, s.name, on)} />
                    : <div className={cn("setting", !s.on && "text-dim")}><span className="flex min-w-0 flex-col"><span dir="auto">{s.name}</span>{s.description && <small className="clamp-2" dir="auto">{s.description}</small>}{g.kind === "yours" && <small className="text-dim">{t.skillSetByHand}</small>}</span></div>}
                  {error && error.at === s.name && <p role="alert" className="text-danger px-3">{error.text}</p>}
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
    </div>
  );
}
