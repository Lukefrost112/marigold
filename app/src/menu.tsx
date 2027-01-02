import { Command } from "cmdk";
import { ArrowDown02Icon, ArrowLeft02Icon, ArrowRight02Icon, ArrowUp02Icon } from "@hugeicons/core-free-icons";
import { Switch } from "radix-ui";
import { useEffect, useRef, useState } from "react";
import { bridge } from "./bridge";
import { ended, menuKeys, type Cmd, type End } from "./commands";
import { t } from "./words";
import type { OpenMenu } from "./types";
import { Button, cn, IconButton } from "./ui";

/** What "/" can be, above the box you type it in. The focus stays there: its arrows, Enter and Tab are handled there too. */
export function Commands({ list, at, onAt, onPick }: { list: Cmd[]; at: string; onAt: (name: string) => void; onPick: (c: Cmd) => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const on = box.current?.querySelector(`[data-value="${CSS.escape(at)}"]`);
    on?.scrollIntoView({ block: "nearest" });
    // The box keeps the focus, so it says which one is chosen.
    const from = document.querySelector("[aria-controls=commands]");
    if (on) from?.setAttribute("aria-activedescendant", on.id);
    return () => from?.removeAttribute("aria-activedescendant");
  }, [at, list]);
  return (
    <Command ref={box} shouldFilter={false} value={at} onValueChange={() => {}} label={t.commandList} className="commands" onMouseDown={(e) => e.preventDefault()}>
      <Command.List className="scroller" id="commands">
        {list.map((c) => (
          <Command.Item key={c.name} value={c.name} onMouseMove={() => at !== c.name && onAt(c.name)} onSelect={() => onPick(c)}>
            {c.sign && <span className="sign" aria-hidden>{c.sign}</span>}<code dir="ltr">{c.name}{c.takes && <span> {c.takes}</span>}</code>
            <small className="cut" dir="auto">{c.what}</small>
            {c.skill && <small className="flex-none">{t.skill}</small>}
          </Command.Item>
        ))}
      </Command.List>
    </Command>
  );
}

const ARROWS = { up: ArrowUp02Icon, down: ArrowDown02Icon, left: ArrowLeft02Icon, right: ArrowRight02Icon };
const PRESSED: Record<string, string> = { ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right", Enter: "enter", " ": "space" };
const HERE = "use this session only";
const ANY_KEYS = [{ keys: ["up", "down"], label: t.move }, { keys: ["enter"], label: "Enter" }];
const cap = (s: string) => (s === HERE ? t.useHere : s.charAt(0).toUpperCase() + s.slice(1));

/** A menu that a command opened in the agent: its choices as buttons, or else its screen with the keys it takes.
 *  Until it is closed, nothing can be sent: it would be typed into the menu. */
export function MenuCard({ name, agent, title, menu, onMenu, onError }: { name: string; agent: string; title: string | undefined; menu: OpenMenu; onMenu: (m: OpenMenu | null) => void; onError: (e: string) => void }) {
  const [busy, setBusy] = useState(false);
  const [once, setOnce] = useState(false);
  const [whole, setWhole] = useState(false);
  useEffect(() => setBusy(false), [menu]);
  const q = whole ? null : menu.question;
  const named = menuKeys(menu.hint);
  // It names only Enter, and has a line that is pointed at: then the pointer moves too, or only the first could be taken.
  const said = named.length && !named.some((k) => k.keys.includes("up")) && named.some((k) => k.keys[0] === "enter") && /^\s*[❯›] \S/m.test(menu.text) ? [{ keys: ["up", "down"], label: t.move }, ...named] : named;
  // A screen of Gemini's or ChatGPT's that nobody here knows says none: those that move and choose.
  const keys = said.length || agent === t.agents.claude || /\besc\b/.test(menu.hint) ? said : ANY_KEYS;
  const forOnce = keys.some((k) => k.keys[0] === "s" && k.label === HERE);
  const card = useRef<HTMLElement>(null);
  const screen = useRef<HTMLPreElement>(null);
  // You asked for it, and in the message box there is nothing to do now: its keys work at once.
  useEffect(() => {
    const on = document.activeElement;
    // Not from the middle of a sentence: one from Claude's queue opens when it opens.
    if (!on || on === document.body || !on.checkVisibility() || (on.closest(".composer") && !(on as HTMLTextAreaElement).value)) (screen.current ?? card.current)?.focus({ preventScroll: true });
  }, [whole]);
  const end = (p: Promise<void>, how: End) => (setBusy(true), void p.then(() => (ended(name, how), onMenu(null)), (e) => (onError(String(e)), setBusy(false))));
  const close = () => busy || end(bridge.menuClose(name), "closed");
  // One after the other: each goes with the line the screen had after the one before.
  const line = useRef(Promise.resolve<OpenMenu | null>(menu));
  const waiting = useRef(0);
  const press = (key: string) => {
    if (busy || waiting.current > 3) return;
    waiting.current++;
    line.current = line.current.then(async (now) => {
      const m = now && (await bridge.menuKey(name, key, now.hint));
      if (!m) ended(name, "chosen");
      onMenu(m);
      return m;
    }).catch((e) => (onError(String(e)), menu)).finally(() => void waiting.current--);
  };
  if (!waiting.current) line.current = Promise.resolve(menu);
  const takes = new Set(keys.flatMap((k) => k.keys));
  const [first, ...more] = menu.text.split("\n");
  const about = q ? q.text.split("\n").slice(1).join(" ").trim() : "";
  return (
    <section ref={card} tabIndex={-1} aria-label={t.menuOf(name)} className="ask opened scroller" onKeyDown={(e) => {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      if (e.key === "Escape") return (e.preventDefault(), e.stopPropagation(), void close());
      const key = PRESSED[e.key];
      if (q && (key === "up" || key === "down")) {
        // Between its buttons: nothing is chosen before Enter.
        e.preventDefault();
        const all = [...card.current!.querySelectorAll<HTMLElement>(".choices .btn")];
        const at = all.indexOf(document.activeElement as HTMLElement);
        all[at < 0 ? q.pointer : (at + (key === "up" ? all.length - 1 : 1)) % all.length]?.focus();
      } else if (!q && key && takes.has(key) && e.target === screen.current) (e.preventDefault(), press(key));
    }}>
      <h2 dir="auto">{q ? first : title ?? t.menuOpen(agent)}</h2>
      {about && <small dir="auto" className="[overflow-wrap:anywhere]">{about}</small>}
      {q ? (
        <div className="choices">
          {q.choices.map((c, i) => (
            <Button key={i} disabled={busy} className={cn(i === q.pointer && "main")} onClick={() => end(bridge.menuChoose(name, q, i, once), "chosen")}>
              <span className="answer stands" dir="auto">{c.label}</span>{c.detail && <small dir="auto">{c.detail}</small>}
            </Button>
          ))}
        </div>
      ) : (
        <div className="what whole"><pre ref={screen} dir="ltr" tabIndex={0} aria-label={t.menuScreen} className="scroller">{[first, ...more].join("\n")}</pre></div>
      )}
      <div className="menu-keys">
        {q ? forOnce && (
          <label className="flex items-center gap-3"><Switch.Root className="switch" aria-label={t.onlyHere} checked={once} disabled={busy} onCheckedChange={setOnce}><Switch.Thumb className="switch-thumb" /></Switch.Root><span aria-hidden>{t.onlyHere}</span></label>
        ) : keys.map(({ keys, label }) => (keys[0]! in ARROWS ? (
          <span key={label} className="flex items-center" role="group" aria-label={cap(label)}>
            {keys.map((k) => <IconButton key={k} label={`${cap(label)}: ${t.arrows[k as keyof typeof ARROWS]}`} i={ARROWS[k as keyof typeof ARROWS]} disabled={busy} onClick={() => press(k)} />)}<small>{label}</small>
          </span>
        ) : <Button key={label} disabled={busy} onClick={() => press(keys[0]!)}>{cap(label)}</Button>))}
        <span className="flex-1" />
        {menu.question && <Button disabled={busy} onClick={() => setWhole(!whole)}>{whole ? t.asButtons : t.asScreen}</Button>}
        <Button disabled={busy} onClick={close}>{t.close}<small><kbd>Esc</kbd></small></Button>
      </div>
    </section>
  );
}
