import { useEffect, useSyncExternalStore } from "react";
import { bridge } from "./bridge";
import { draft, setDraft } from "./drafts";
import { t } from "./words";

/** Talking instead of typing. The microphone is recorded by the program and the words written down by Whisper, on this
 *  computer; what comes back is put where the caret is, never sent by itself.
 *  `to`: whose text it goes to, fixed when it starts: you may be in another session when the words come.
 *  `how`: held down (a key or the button), so letting go stops, or clicked, so a click stops. */
export type Voice =
  | { kind: "idle" }
  | { kind: "listening"; to: string; level: number; how: "hold" | "click" }
  | { kind: "writing"; to: string; warming: boolean }
  | { kind: "error"; to: string; text: string };

/** The longest it listens; the program stops at the same time. */
const LONGEST = 120_000;

let state: Voice = { kind: "idle" };
/** Where the words go when talking starts with the key for the whole computer: the session the bar is on. */
let target: string | null = null;
let starting: Promise<boolean> | null = null;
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

export function talk(how: "hold" | "click", to = target) {
  if (!to || state.kind === "listening" || state.kind === "writing") return;
  set({ kind: "listening", to, level: 0, how });
  starting = bridge.voiceStart().then(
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
  set(keep ? { kind: "writing", to, warming: false } : { kind: "idle" });
  if (!(await started)) return;
  try {
    const text = await bridge.voiceStop(keep);
    if (!keep) return;
    if (text) put(to, text);
    set(text ? { kind: "idle" } : { kind: "error", to, text: t.voiceNothing });
  } catch (e) {
    set({ kind: "error", to, text: String(e) });
  }
}

/** Where the caret is, or at the end when that box isn't on the page any more. A space on either side if there is none. */
function put(to: string, text: string) {
  const now = draft(to), el = boxes.get(to), here = el?.value === now;
  const before = now.slice(0, here ? el!.selectionStart : now.length), after = now.slice(here ? el!.selectionEnd : now.length);
  const start = before + (before && !/\s$/.test(before) ? " " : "") + text;
  setDraft(to, start + (after && !/^\s/.test(after) ? " " : "") + after);
  if (here) requestAnimationFrame(() => el!.setSelectionRange(start.length, start.length));
}

/** How loud, and that Whisper has to start first. Once in each window; only the one that listens takes them. */
export function useVoiceLevel() {
  useEffect(() => {
    const offs = [
      bridge.onVoiceLevel((level) => state.kind === "listening" && set({ ...state, level })),
      bridge.onVoiceWarming(() => state.kind === "writing" && set({ ...state, warming: true })),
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
