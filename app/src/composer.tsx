import { ArrowUp02Icon, Cancel01Icon, File01Icon, StopIcon } from "@hugeicons/core-free-icons";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { bridge } from "./bridge";
import { asCommand, ended, suggest, useCommands, type Cmd } from "./commands";
import { addPics, picsOf, removePic, setDraft, sendDraft, useDraft, usePics, useSending } from "./drafts";
import { baseName, shortPath, windowsToWsl } from "./logic";
import { emojiAt, findEmoji, useEmoji, written } from "./emoji";
import { Commands } from "./menu";
import { ModePick } from "./mode";
import { useSetup } from "./first";
import { Heard, Mic, useHoldToTalk } from "./talk";
import { clearVoiceError, setVoiceTarget, talkingTo, useVoice } from "./voice";
import { t } from "./words";
import type { Mode, Row } from "./types";
import { Glide, resize } from "./motion";
import { cn, Icon } from "./ui";

/** The box you write in. Its text stays when sending fails. `blocked`: a question is open, and it comes first (`notYou`: one that you may not answer).
 *  `locked`: the running keeper does not take messages from this window yet. `hurry`: Ctrl+Enter sends at once, whatever `row` says. `onNow`: there are messages in
 *  Claude's queue, and this sends them (Ctrl+Enter with nothing typed). `menu`: a menu is open in Claude, and what is sent
 *  would be typed into it. `shell`: a "!" command runs, which can be stopped too (its status is not always "working"). */
export function Composer({ row, blocked, notYou = false, menu = false, shell = false, locked, onError, onSent, onNow, hurry = false, onResume, mode = null, onMode, compact }: { row: Row; blocked: boolean; notYou?: boolean; menu?: boolean; shell?: boolean; locked: boolean; onError: (e: string | null) => void; onSent?: () => void; onNow?: () => void; hurry?: boolean; onResume?: () => void; mode?: Mode | null; onMode?: (to: Mode | null) => Promise<void>; compact?: boolean }) {
  const text = useDraft(row.name);
  const sending = useSending(row.name);
  const pics = usePics(row.name);
  const [over, setOver] = useState(false);
  const ref = useRef<HTMLTextAreaElement>(null);
  const grown = useRef<Animation | undefined>(undefined);
  const here = useRef(true);
  useEffect(() => ((here.current = true), () => void (here.current = false)), []);
  // In the bar, what you say with the key for the whole computer goes to this session.
  useEffect(() => {
    if (!compact) return;
    setVoiceTarget(row.name);
    return () => setVoiceTarget(null);
  }, [compact, row.name]);
  useLayoutEffect(() => {
    const el = ref.current!, was = el.offsetHeight;
    grown.current?.cancel(); // or it would be measured, not the text
    el.style.height = "0";
    const to = Math.min(el.scrollHeight, compact ? 68 : 240);
    el.style.height = `${to}px`;
    // A line more while you type is there at once. Sent, or a whole dictation: the box goes there, and the chat above it follows.
    if (!compact) grown.current = resize(el, was, to);
  }, [text, compact]);
  const gone = row.status === "exited";
  const canTalk = !!useSetup()?.voice;
  const hold = useHoldToTalk(row.name, !gone && !locked && canTalk);
  const working = row.status === "working" && !locked;
  const said = talkingTo(useVoice(), row.name);
  const can = !said && (text.trim() !== "" || pics.length > 0) && !sending && !blocked && !menu && !gone && !locked;
  // Files dropped on the window go with the next message, as the paths Claude sees.
  useEffect(() => {
    if (gone || locked) return;
    return bridge.onDrop((d) => {
      if (typeof d === "boolean") return setOver(d);
      setOver(false);
      addPics(row.name, d.map((p) => ({ path: windowsToWsl(p), name: baseName(p) })));
      ref.current?.focus();
    });
  }, [row.name, gone, locked]);
  // A pasted picture is saved where Claude can open it (it can't see this clipboard); text pastes as text.
  const paste = (e: React.ClipboardEvent) => {
    const files = [...e.clipboardData.files].filter((f) => f.type.startsWith("image/"));
    if (!files.length) return;
    if (!e.clipboardData.getData("text/plain")) e.preventDefault();
    onError(null);
    const name = row.name;
    void (async () => {
      for (const f of files) {
        try {
          const path = await bridge.savePicture(new Uint8Array(await f.arrayBuffer()));
          addPics(name, [{ path, name: t.pastedPicture(picsOf(name).filter((p) => p.url).length + 1), url: URL.createObjectURL(f) }]);
        } catch (err) {
          onError(String(err));
        }
      }
    })();
  };
  const goes = !working || text.trim() !== "" || pics.length > 0;
  // Claude reads what is sent while it works when it gets to it; Ctrl+Enter doesn't wait for that.
  const atOnce = working && (row.agent !== "other" || hurry);
  // "/": what it can be. Esc puts the list away until something else is typed.
  const agent = row.agent !== "other" && !gone && !locked ? row.agent : null;
  const [put, setPut] = useState("");
  const typing = !!agent && !compact && !menu && !blocked && /^\/[\w:-]*$/.test(text) && put !== text;
  const all = useCommands(typing, agent ?? "claude");
  // ":smi": an emoji. Where the cursor stands decides, so it is remembered.
  const [cursor, setCursor] = useState(0);
  const colon = !typing && !gone && !locked && put !== text && !/^[!/]/.test(text) ? emojiAt(text, Math.min(cursor, text.length)) : null;
  const emoji = useEmoji(text.includes(":"));
  const list = typing ? suggest(text, all) : colon ? findEmoji(emoji, colon.query) : [];
  const [at, setAt] = useState("");
  // What is marked is what Enter takes. Something that only has the word in it is marked when you go to it: "/help" is
  // a command too, though not in the list.
  const on = list.find((c) => c.name === at) ?? (list[0]?.sign || list[0]?.name.startsWith(text) ? list[0] : undefined);
  useEffect(() => setAt(""), [text]);
  // Set together with the text: a frame later, the next letters would be in already, and the cursor would jump back between them.
  const place = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (place.current !== null) ref.current?.setSelectionRange(place.current, place.current);
    place.current = null;
  }, [text]);
  const type = (now: string, at: number) => {
    setDraft(row.name, now);
    setCursor(at);
    place.current = at;
  };
  const take = (c: Cmd) => {
    if (c.sign && colon) return type(text.slice(0, colon.start) + c.sign + text.slice(cursor), colon.start + c.sign.length), ref.current?.focus();
    setDraft(row.name, c.name + " ");
    ref.current?.focus();
  };
  // Gemini has no "!" from here: it reads that as a message.
  const asked = agent ? asCommand(text) : null, command = agent !== "claude" && asked && (asked.shell ? agent === "gemini" : !all.some((c) => c.name === asked.name)) ? null : asked;
  const says = !command || list.length ? null : command.shell ? (working ? t.runsInShellNext : t.runsInShell)(shortPath(row.cwd), t.agents[agent ?? "other"]) : all.find((c) => c.name === command.name)?.what || t.runsAsCommand;
  const send = async (now = false) => {
    if (!can) return now && !text.trim() && !pics.length && !sending ? onNow?.() : undefined;
    ref.current?.focus(); // now, not when it is done: by then you may be in your terminal
    onError(null);
    // Gemini's and ChatGPT's own list goes on in this session, and says which conversation it has only at the next message. Marigold's
    // Resume opens each as a session of its own.
    if (agent && agent !== "claude" && onResume && /^\/(resume|switch)$/.test(text.trim())) return (setDraft(row.name, ""), onResume());
    try {
      if (await sendDraft(row.name, now && atOnce, agent ?? "other", working)) onSent?.();
    } catch (e) {
      onError(here.current ? String(e) : t.notDelivered(row.name, String(e)));
    }
  };
  // Not over a question or a menu: there Shift+Tab would answer it.
  const [turning, setTurning] = useState(0);
  const canTurn = !!agent && !!onMode && !blocked && !menu;
  const turn = (to: Mode | null) => {
    setTurning((n) => n + 1);
    void onMode!(to).finally(() => here.current && setTurning((n) => n - 1));
  };
  const hint = locked ? t.hintLocked : gone ? t.hintGone(row.name) : blocked ? notYou ? t.hintOwner : t.hintBlocked : menu ? t.hintMenu : (working ? t.hintWorking : compact || !canTalk ? t.message : t.messageOrTalk)(row.name.length > 40 ? row.name.slice(0, 39) + "…" : row.name);
  return (
    <>
    {list.length > 0 && <Commands list={list} at={on?.name ?? ""} onAt={setAt} onPick={take} />}
    <div className={cn("composer say", over && "over")} onClick={(e) => e.target === e.currentTarget && ref.current?.focus()}>
      {over && <p className="drop-here" aria-live="polite">{t.dropHere}</p>}
      {pics.length > 0 && (
        <Glide role="list" className="pics" aria-label={t.goingWith} order={pics.map((p) => p.path).join("\n")}>
          {pics.map((p) => (
            <div role="listitem" key={p.path} data-glide={p.path} className="pic" title={p.path}>
              {p.url ? <img src={p.url} alt="" /> : <span className="pic-icon"><Icon i={File01Icon} /></span>}
              <span className="cut" dir="auto">{p.name}</span>
              <button type="button" className="btn round small" aria-label={t.removeFile(p.name)} onClick={() => (removePic(row.name, p.path), ref.current?.focus())}><Icon i={Cancel01Icon} size={16} /></button>
            </div>
          ))}
        </Glide>
      )}
      {says && <small id="says" className="says cut" dir="auto">{says}</small>}
      {!compact && <Heard to={row.name} />}
      <textarea
        ref={(el) => ((ref.current = el), hold.ref(el))}
        autoFocus
        rows={1}
        dir={command ? "ltr" : "auto"}
        value={text}
        aria-describedby={says ? "says" : undefined}
        aria-controls={list.length ? "commands" : undefined}
        aria-autocomplete={list.length ? "list" : undefined}
        spellCheck={!command && !typing}
        disabled={gone || locked}
        readOnly={said}
        placeholder={hint}
        aria-label={t.message(row.name)}
        className={cn("scroller", (command || typing) && "code")}
        onChange={(e) => {
          const el = e.target, end = el.selectionStart, done = el.value[end - 1] === ":" && el.value.length > text.length ? written(emoji, el.value, end) : null;
          clearVoiceError();
          if (done) return type(done.text, done.cursor);
          setDraft(row.name, el.value);
          setCursor(end);
        }}
        onSelect={(e) => setCursor(e.currentTarget.selectionStart)}
        onPaste={paste}
        onKeyUp={hold.up}
        onKeyDown={(e) => {
          if (hold.down(e)) return;
          if (list.length && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.nativeEvent.isComposing) {
            const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
            if (step) return (e.preventDefault(), setAt(list.at(on ? (list.indexOf(on) + step) % list.length : step < 0 ? -1 : 0)!.name));
            if (e.key === "Escape") return (e.preventDefault(), e.stopPropagation(), setPut(text));
            // Enter finishes the name; when it is all there, it sends it.
            if (e.key === "Tab" || (e.key === "Enter" && on && on.name !== text)) return (e.preventDefault(), take(on ?? list[0]!));
          }
          // As in the terminal: the next mode.
          if (e.key === "Tab" && e.shiftKey && !e.ctrlKey && !e.altKey && !e.nativeEvent.isComposing && canTurn) return (e.preventDefault(), turn(null));
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            void send(e.ctrlKey && !e.altKey);
          }
        }}
      />
      {agent && onMode && <ModePick row={row} mode={mode} busy={turning > 0} disabled={!canTurn} onPick={turn} onClosed={() => ref.current?.focus()} />}
      <Mic to={row.name} disabled={gone || locked} how={compact ? t.talkHow : t.talkHere} />
      <Glide className="acts" order={`${working || shell} ${goes}`}>
      {(working || shell) && <button type="button" data-glide="stop" className="stop" aria-label={t.stopOne(row.name)} data-word={!goes || undefined} title={t.stopWhat} onClick={() => (ref.current?.focus(), void bridge.interrupt(row.name).then(() => ended(row.name, "stopped")).catch((e) => onError(String(e))))}><Icon i={StopIcon} />{!goes && !compact && <span>{t.stop}</span>}</button>}
      {goes && <button type="button" data-glide="go" className="go" aria-label={t.send} title={blocked ? notYou ? t.hintOwner : t.hintBlocked : menu ? t.hintMenu : atOnce ? t.sendHowWorking : t.sendHow} disabled={!can} onClick={() => void send()}><Icon i={ArrowUp02Icon} size={22} /></button>}
      </Glide>
    </div>
    </>
  );
}
