import { useEffect, useSyncExternalStore } from "react";
import { bridge } from "./bridge";
import { draft, givenBack, isIt, setDraft } from "./drafts";
import { t } from "./words";

/** Talking instead of typing. The microphone is recorded by the program and the words written down by Whisper, on this
 *  computer, while you talk: they stand where the caret was, so a wrong one can be corrected in the same breath. Nothing
 *  is ever sent by itself.
 *  `to`: whose text it goes to, fixed when it starts: you may be in another session when the words come.
 *  `how`: held down (a key or the button), so letting go stops, or clicked, so a click stops. */
export type Voice =
  | { kind: "idle" }
  | { kind: "listening"; to: string; level: number; how: "hold" | "click"; warming: boolean }
  | { kind: "writing"; to: string; warming: boolean }
  | { kind: "error"; to: string; text: string };

/** The longest it listens, for a microphone somebody forgot; the program stops at the same time. */
const LONGEST = 30 * 60_000;

let state: Voice = { kind: "idle" };
/** Where the words go when talking starts with the key for the whole computer: the session the bar is on. */
let target: string | null = null;
let starting: Promise<boolean> | null = null;
/** The text on either side of what is being said, as it was when talking began. */
let around: { before: string; after: string } | null = null;
let original = "";
let timer: ReturnType<typeof setTimeout> | undefined;
const listeners = new Set<() => void>();
const set = (s: Voice) => ((state = s), listeners.forEach((f) => f()));

export const voice = () => state;
export const useVoice = () => useSyncExternalStore((f) => (listeners.add(f), () => void listeners.delete(f)), () => state);
export const setVoiceTarget = (name: string | null) => void (target = name);
/** An error stays until you talk again or type. */
export const clearVoiceError = () => state.kind === "error" && set({ kind: "idle" });
/** The box on the page a text is typed in: it knows where the caret is. */
const boxes = new Map<string, HTMLTextAreaElement>();
export const voiceBox = (to: string) => (el: HTMLTextAreaElement | null) => void (el ? boxes.set(to, el) : boxes.delete(to));

/** Whether the text of `to` is being written by talking. Until it's done, keys leave that text alone. */
export const talkingTo = (v: Voice, to: string) => (v.kind === "listening" || v.kind === "writing") && v.to === to;

/** Names Whisper can't guess: the sessions and projects of this window. */
let names: string[] = [];
export const setVoiceNames = (n: string[]) => void (names = n);
const KNOWN = "Claude Code, Marigold, WSL, GitHub, pull request, commit, TypeScript";

/** `at`: the caret or selection, when the box itself is just being changed and can't be asked. */
export function talk(how: "hold" | "click", to = target, at?: [number, number]) {
  if (!to || state.kind === "listening" || state.kind === "writing") return;
  const now = draft(to), el = boxes.get(to);
  const [from, until] = at ?? (el?.value === now ? [el.selectionStart, el.selectionEnd] : [now.length, now.length]);
  around = { before: now.slice(0, from), after: now.slice(until) };
  // A selection is replaced by the first words, as when you type; Esc brings it back.
  original = now;
  set({ kind: "listening", to, level: 0, how, warming: false });
  starting = bridge.voiceStart([...new Set([KNOWN, ...names])].join(", ") + ".", navigator.language.slice(0, 2)).then(
    () => true,
    (e) => (set({ kind: "error", to, text: String(e) }), false),
  );
  clearTimeout(timer);
  timer = setTimeout(() => void done(true), LONGEST);
}

/** Started by a short click: then a click stops it, not letting go. */
export const wasClicked = () => state.kind === "listening" && set({ ...state, how: "click" });

/** Stop listening. `keep`: write it down; otherwise it is thrown away (Esc, the bar closed). */
export async function done(keep = true) {
  if (state.kind !== "listening" || !starting) return;
  clearTimeout(timer);
  const started = starting, { to } = state;
  starting = null;
  set(keep ? { kind: "writing", to, warming: state.warming } : { kind: "idle" });
  if (!keep) setDraft(to, original);
  if (!(await started)) return;
  try {
    const text = await bridge.voiceStop(keep);
    if (!keep) return;
    if (text) put(to, text);
    else setDraft(to, original);
    set(text ? { kind: "idle" } : { kind: "error", to, text: t.voiceNothing });
  } catch (e) {
    set({ kind: "error", to, text: String(e) });
  }
}

/** Something comes into the text while you talk (a message given back): before all of it, also when Esc takes the words away. */
export function putBefore(to: string, text: string) {
  setDraft(to, [text, draft(to)].filter(Boolean).join("\n"));
  if (!talkingTo(state, to) || !around) return;
  around.before = `${text}\n${around.before}`;
  original = [text, original].filter(Boolean).join("\n");
}
/** Whether this is the box that is being talked into: it has its own Esc. */
export const isVoiceBox = (el: Element) => state.kind === "listening" && boxes.get(state.to) === el;

/** What you go on saying belongs to the session, not to its old name. */
export function voiceRenamed(from: string, to: string) {
  if (state.kind !== "idle" && state.to === from) set({ ...state, to });
}

/** What was said so far, where the caret was when it began. A space on either side if there is none. */
function put(to: string, text: string) {
  if (!around) return;
  const { before, after } = around;
  const start = before + (before && !/\s$/.test(before) ? " " : "") + text;
  setDraft(to, start + (after && !/^\s/.test(after) ? " " : "") + after);
  requestAnimationFrame(() => {
    const el = boxes.get(to);
    if (!el?.value.startsWith(start)) return;
    el.setSelectionRange(start.length, start.length);
    // The newest words stay in view when the box is as high as it gets.
    if (!after) el.scrollTop = el.scrollHeight;
  });
}

/** How loud, the words, and that Whisper has to start first. Once in each window; only the one that listens takes them. */
export function useVoiceLevel() {
  useEffect(() => {
    const offs = [
      bridge.onVoiceLevel((level) => state.kind === "listening" && set({ ...state, level })),
      bridge.onVoiceWarming(() => (state.kind === "listening" || state.kind === "writing") && set({ ...state, warming: true })),
      bridge.onVoiceWords((text) => {
        if (state.kind !== "listening") return;
        put(state.to, text);
        if (state.warming) set({ ...state, warming: false });
      }),
      bridge.onVoiceTrouble((text) => {
        if (state.kind !== "listening") return; // when it was already stopped, that answer says it
        clearTimeout(timer);
        starting = null;
        set({ kind: "error", to: state.to, text });
        void bridge.voiceStop(false);
      }),
    ];
    return () => offs.forEach((off) => off());
  }, []);
}

/** The key for the whole computer (hold Ctrl+Alt+Space), and the bar closing. Once, in the bar. */
export function useVoiceEvents() {
  useVoiceLevel();
  useEffect(() => {
    const offs = [bridge.onTalk((down) => (down ? talk("hold") : void done(true))), bridge.onBar((on) => !on && void done(false))];
    return () => offs.forEach((off) => off());
  }, []);
}

/** What Stop took back out of the prompt goes into the message box again: in this window and in a guest's. */
export function useStoppedWords() {
  useEffect(() => bridge.onBack((d) => {
    const text = givenBack(d.session, d.back), now = draft(d.session);
    if (text && (!now.trim() || !isIt(text, now))) putBefore(d.session, text);
  }), []);
}
