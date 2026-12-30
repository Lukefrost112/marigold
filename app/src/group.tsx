import { ArrowUp02Icon, Cancel01Icon, StopIcon, UserAdd01Icon } from "@hugeicons/core-free-icons";
import { DropdownMenu } from "radix-ui";
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { bridge } from "./bridge";
import type { Cmd } from "./commands";
import { setDraft, useDraft } from "./drafts";
import { emojiAt, findEmoji, useEmoji, written } from "./emoji";
import { atName, inGroup } from "./logic";
import { Commands } from "./menu";
import { Face } from "./projects";
import { play } from "./sounds";
import type { Row, Talk } from "./types";
import { Button, Icon, Tip } from "./ui";
import { t } from "./words";

/** Where its draft is kept, beside those of the sessions: no session can have this name. */
const HERE = "the group chat";

/** Yours that are on their way, or just arrived: until the log has them too. */
let going: (Talk & { going?: boolean })[] = [];
const told = new Set<() => void>();
const put = (next: typeof going) => ((going = next), told.forEach((f) => f()));
export const useGoing = () => useSyncExternalStore((f) => (told.add(f), () => void told.delete(f)), () => going);
/** Those the log doesn't have yet. */
export const notYet = (all: Talk[], mine: typeof going) => mine.filter((m) => !all.some((a) => a.you && a.text === m.text && a.you.stop === m.you!.stop && Math.abs(a.at - m.at) < 60_000));

async function say(names: string[], text: string, stop: boolean): Promise<boolean> {
  const mine: (typeof going)[number] = { at: Date.now(), from: "", to: "", text, cut: false, state: "arrived", going: true, you: { to: names.map((name) => ({ name, how: "told" })), stop } };
  put([...going.slice(-20), mine]);
  void play("sent");
  const to = await bridge.groupSay(names, text, stop).catch((e) => names.map((name) => ({ name, how: "lost" as const, why: String(e) })));
  put(going.map((g) => (g === mine ? { ...mine, going: false, you: { to, stop } } : g)));
  return to.some((g) => g.how !== "lost");
}

/** Everybody stops, at once and without a question before it: a session that was stopped goes on when you write to it. */
export const stopEverybody = (rows: Row[]) => say(inGroup(rows).map((r) => r.name), t.stopSaid, true);

export function StopAll({ rows }: { rows: Row[] }) {
  const busy = useGoing().some((g) => g.going && g.you!.stop);
  return <Tip text={t.stopAllHow}><Button className="soft stop-all" disabled={busy} onClick={() => void stopEverybody(rows)}><Icon i={StopIcon} size={18} />{busy ? t.stopping : t.stopAll}</Button></Tip>;
}

/** Where you write to them. Who gets it stands beside the words and is never guessed: without one, nothing can be sent. */
export function GroupBox({ rows, first }: { rows: Row[]; /** The one whose messages are shown. */ first: string | null }) {
  const all = inGroup(rows);
  const text = useDraft(HERE);
  const [every, setEvery] = useState(false);
  const [some, setSome] = useState<string[]>([]);
  const names = every ? all.map((r) => r.name) : some.filter((n) => all.some((r) => r.name === n));
  const [busy, setBusy] = useState(false);
  const can = text.trim() !== "" && names.length > 0 && !busy;
  const ref = useRef<HTMLTextAreaElement>(null);
  useEffect(() => void (first && !every && !some.length && setSome([first])), [first]);
  useLayoutEffect(() => {
    const el = ref.current!;
    el.style.height = "0";
    el.style.height = `${Math.min(el.scrollHeight, 180)}px`;
  }, [text]);

  const [cursor, setCursor] = useState(0);
  const [away, setAway] = useState("");
  const at = away !== text ? atName(text, Math.min(cursor, text.length)) : null;
  const emoji = useEmoji(text.includes(":"));
  const colon = at || away === text ? null : emojiAt(text, Math.min(cursor, text.length));
  const list: Cmd[] = at
    ? [...(t.all.toLowerCase().startsWith(at.query) || "all".startsWith(at.query) ? [{ name: t.all, takes: "", what: t.allOf(all.length), skill: false }] : []),
       ...all.filter((r) => r.name.toLowerCase().includes(at.query)).sort((a, b) => +b.name.toLowerCase().startsWith(at.query) - +a.name.toLowerCase().startsWith(at.query)).map((r) => ({ name: r.name, takes: "", what: r.doing ?? "", skill: false }))]
    : colon ? findEmoji(emoji, colon.query) : [];
  const [marked, setMarked] = useState("");
  const on = list.find((c) => c.name === marked) ?? list[0];
  useEffect(() => setMarked(""), [text]);
  const place = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (place.current !== null) ref.current?.setSelectionRange(place.current, place.current);
    place.current = null;
  }, [text]);
  const type = (now: string, to: number) => (setDraft(HERE, now), setCursor(to), (place.current = to));
  const add = (name: string) => (name === t.all ? setEvery(true) : (setEvery(false), setSome((s) => (s.includes(name) ? s : [...s, name]))));
  const take = (c: Cmd) => {
    ref.current?.focus();
    if (colon) return type(text.slice(0, colon.start) + c.sign + text.slice(cursor), colon.start + c.sign!.length);
    if (!at) return;
    add(c.name);
    // At the beginning it only says who; in a sentence its name is a word of it. Never with the "@": in Claude that is a file.
    const word = text.slice(0, at.start).trim() && c.name !== t.all ? c.name : "";
    type(text.slice(0, at.start) + word + text.slice(cursor).replace(word ? /^$/ : /^\s+/, ""), at.start + word.length);
  };
  const drop = (name: string | null) => (name === null ? setEvery(false) : setSome((s) => s.filter((n) => n !== name)), ref.current?.focus());
  const send = async () => {
    if (!can) return;
    const words = text.trim();
    setBusy(true);
    setDraft(HERE, "");
    // To everyone is said each time anew.
    setEvery(false);
    const some = await say(names, words, false);
    setBusy(false);
    if (!some) setDraft(HERE, [words, ref.current?.value].filter(Boolean).join("\n"));
  };
  return (
    <div className="dock group-box">
      {list.length > 0 && <Commands list={list} at={on?.name ?? ""} onAt={setMarked} onPick={take} />}
      <div className="composer say" onClick={(e) => e.target === e.currentTarget && ref.current?.focus()}>
        <div className="to">
          {(every ? [null] : names).map((n) => {
            const r = rows.find((x) => x.name === n);
            return <span key={n ?? ""} className="chip">{r && <Face row={r} />}<span className="cut" dir="auto">{n ?? t.allOf(all.length)}</span><button type="button" className="btn round small" aria-label={t.notTo(n ?? t.all)} onClick={() => drop(n)}><Icon i={Cancel01Icon} size={14} /></button></span>;
          })}
          <DropdownMenu.Root>
            <DropdownMenu.Trigger className="chip add" aria-label={t.pickWho}><Icon i={UserAdd01Icon} size={16} />{!names.length && t.pickWho}</DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content align="start" side="top" sideOffset={6} className="menu grows scroller z-50 max-h-[min(420px,var(--radix-dropdown-menu-content-available-height))] w-64 overflow-y-auto" onCloseAutoFocus={(e) => (e.preventDefault(), ref.current?.focus())}>
                {[t.all, ...all.map((r) => r.name).filter((n) => every || !some.includes(n))].map((n) => <DropdownMenu.Item key={n} className="menu-item" onSelect={() => add(n)}><span className="cut" dir="auto">{n === t.all ? t.allOf(all.length) : n}</span></DropdownMenu.Item>)}
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        </div>
        <textarea ref={ref} autoFocus rows={1} dir="auto" value={text} className="scroller" placeholder={t.groupHint(names.length)} aria-label={t.message(t.talks)}
          aria-controls={list.length ? "commands" : undefined} aria-autocomplete={list.length ? "list" : undefined}
          onChange={(e) => {
            const el = e.target, end = el.selectionStart, done = el.value[end - 1] === ":" && el.value.length > text.length ? written(emoji, el.value, end) : null;
            if (done) return type(done.text, done.cursor);
            setDraft(HERE, el.value);
            setCursor(end);
          }}
          onSelect={(e) => setCursor(e.currentTarget.selectionStart)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (list.length && !e.ctrlKey && !e.altKey && !e.shiftKey) {
              const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
              if (step) return (e.preventDefault(), setMarked(list.at((list.indexOf(on!) + step) % list.length)!.name));
              if (e.key === "Escape") return (e.preventDefault(), e.stopPropagation(), setAway(text));
              if (e.key === "Tab" || e.key === "Enter") return (e.preventDefault(), take(on!));
            }
            if (e.key === "Backspace" && !text && names.length) return (e.preventDefault(), drop(every ? null : names.at(-1)!));
            if (e.key === "Enter" && !e.shiftKey) (e.preventDefault(), void send());
          }} />
        <div className="acts"><button type="button" className="go" aria-label={names.length ? t.sendToN(names.length) : t.send} title={names.length ? t.sendToN(names.length) : t.pickWho} disabled={!can} onClick={() => void send()}><Icon i={ArrowUp02Icon} size={22} /></button></div>
      </div>
    </div>
  );
}
