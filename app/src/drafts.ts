import { play } from "./sounds";
import { useSyncExternalStore } from "react";
import { bridge } from "./bridge";
import { asCommand, leavesNothing, went } from "./commands";
import type { Agent, Item } from "./types";
import { t } from "./words";

/** What is typed for each session and not sent yet. It belongs to the session, not to the
 *  box on the screen: switching away while it is being sent must neither lose it nor send
 *  it twice. Kept while the window is open (a reload too). Only when Marigold is opened again for a new version do they wait on the disk, until
 *  the new window has them. */
const KEY = "drafts";
/** There is none in the tests, where no window is. */
const kept = (key: string) => (typeof sessionStorage === "undefined" ? null : sessionStorage.getItem(key));
/** The new version is a new program: what this window kept for itself is gone in it. The small windows leave it for the big one. */
if (typeof localStorage !== "undefined" && !/bar|note/.test(location.search)) {
  for (const key of [KEY, "draft-pics"]) {
    const over = localStorage.getItem(`over-${key}`);
    if (over !== null && sessionStorage.getItem(key) === null) sessionStorage.setItem(key, over);
    localStorage.removeItem(`over-${key}`);
  }
}
export async function reopen() {
  const drop = () => [KEY, PICS].forEach((key) => localStorage.removeItem(`over-${key}`));
  for (const key of [KEY, PICS]) localStorage.setItem(`over-${key}`, sessionStorage.getItem(key) ?? "{}");
  await bridge.reopen().catch((e) => (drop(), Promise.reject(e)));
}
const drafts = new Map<string, string>(Object.entries(JSON.parse(kept(KEY) ?? "{}") as Record<string, string>));
const sending = new Set<string>();
const listeners = new Set<() => void>();
const listen = (f: () => void) => (listeners.add(f), () => void listeners.delete(f));
const changed = () => listeners.forEach((f) => f());

export const draft = (name: string) => drafts.get(name) ?? "";

export function setDraft(name: string, text: string) {
  if (text) drafts.set(name, text);
  else drafts.delete(name);
  try {
    sessionStorage.setItem(KEY, JSON.stringify(Object.fromEntries(drafts)));
  } catch { /* too long to keep over a reload */ }
  changed();
}

export const useDraft = (name: string) => useSyncExternalStore(listen, () => draft(name));

/** Pictures and files going with the next message: Linux paths Claude can open. `url` is a picture's
 *  thumbnail while the window is open (not kept over a reload; the name stays). */
export type Pic = { path: string; name: string; url?: string };
const PICS = "draft-pics";
const NONE: Pic[] = [];
const pics = new Map<string, Pic[]>(Object.entries(JSON.parse(kept(PICS) ?? "{}") as Record<string, Pic[]>));
const keepPics = () => {
  try {
    sessionStorage.setItem(PICS, JSON.stringify(Object.fromEntries([...pics].map(([k, v]) => [k, v.map(({ path, name }) => ({ path, name }))]))));
  } catch { /* fine */ }
  changed();
};
export const picsOf = (name: string) => pics.get(name) ?? NONE;
export const usePics = (name: string) => useSyncExternalStore(listen, () => picsOf(name));
export function addPics(name: string, add: Pic[]) {
  const had = picsOf(name);
  pics.set(name, [...had, ...add.filter((p) => !had.some((h) => h.path === p.path))]);
  keepPics();
}
export function removePic(name: string, path: string) {
  const left = picsOf(name).filter((p) => p.path !== path);
  if (left.length) pics.set(name, left);
  else pics.delete(name);
  keepPics();
}
/** What it is called now: what was begun under the old name ends under the new one. */
const names = new Map<string, string>();
export const nameNow = (name: string): string => (names.has(name) ? nameNow(names.get(name)!) : name);
/** A rename takes all of it along: what is written and its pictures, what is on its way, and what Stop may still give back. */
export function renamed(from: string, to: string) {
  if (from === to) return;
  names.delete(to);
  names.set(from, to);
  if (draft(from)) (setDraft(to, [draft(from), draft(to)].filter(Boolean).join("\n")), setDraft(from, ""));
  if (pics.has(from)) (pics.set(to, picsOf(from)), pics.delete(from), keepPics());
  for (const m of [sent, ways, lengths] as Map<string, unknown>[]) if (m.has(from)) (m.set(to, m.get(from)), m.delete(from));
  if (sending.delete(from)) sending.add(to);
  changed();
}

/** The message as sent: the text, then the paths (quoted when they need it), each on its own line. */
export function withPaths(text: string, paths: string[]): string {
  const quoted = paths.map((p) => (/^[\w./~+,:@%-]+$/.test(p) ? p : `'${p.replaceAll("'", "'\\''")}'`));
  // In a shell command a new line would be a command of its own.
  return [text, quoted.join(/^!/.test(text) ? " " : "\n")].filter(Boolean).join(/^!/.test(text) ? " " : "\n\n");
}
/** Sent, and not written down by Claude yet: it stands in the chat at once, or in the queue while Claude works. */
/** `queued`: Claude was at work when it was sent, so it waits in the queue. Any other stands in the chat from the start, and stays there. */
export interface OnWay { id: number; text: string; at: number; after: number; queued: boolean }
const NO_WAY: OnWay[] = [];
const ways = new Map<string, OnWay[]>();
const lengths = new Map<string, number>();
let last = 0;
const setWays = (name: string, list: OnWay[]) => (list.length ? ways.set(name, list) : ways.delete(name), changed());
export const useOnWay = (name: string) => useSyncExternalStore(listen, () => ways.get(name) ?? NO_WAY);
/** Claude writes "[Image #3]" for the path of a picture. */
const plain = (s: string) => s.replace(/\[Image #\d+\]|guest-picture:\S+|'[^'\n]+\.(?:png|jpe?g|gif|webp)'|\S+\.(?:png|jpe?g|gif|webp)(?=\s|$)/gi, " ").replace(/\s+/g, " ").trim();
/** A message that Stop took out of the agent's prompt (chat.rs, `Back`). */
export interface Back { shown: string; text: string; from: string | null; cut: boolean; /** The conversation has it: `text` is what was sent. */ known: boolean }
/** The last messages sent from here, whole and with their pictures, oldest first: the prompt shows only parts of a long one, and two that
 *  were stopped together as one. */
interface Sent { id: number; text: string; whole: string; pics: Pic[]; at: number }
const sent = new Map<string, Sent[]>();
const PICTURES = /guest-picture:\S+|'[^'\n]*\/[^'\n]*\.(?:png|jpe?g|gif|webp)'|\S*\/\S*\.(?:png|jpe?g|gif|webp)(?=\s|$)/gi;
/** Can what the prompt showed be this message? For a long paste it shows "[Pasted text #2 +3 lines]", for a picture "[Image #1]". */
export function showsIt(shown: string, whole: string): boolean {
  const bare = (s: string) => s.replace(/\[Image #\d+\]/g, "").replace(/\s+/g, "");
  const marks = [...shown.matchAll(/\[Pasted text #[^\]]*\]/g)], parts = shown.split(/\[Pasted text #[^\]]*\]/).map(bare);
  // Two messages of a picture each are not the second one alone.
  const pictures = shown.match(/\[Image #\d+\]/g)?.length ?? 0, has = whole.match(PICTURES)?.length ?? 0;
  if (has && pictures > has) return false;
  const all = bare(whole.replace(PICTURES, ""));
  if (!marks.length) return all.startsWith(parts[0]!) && (!!parts[0] || pictures > 0);
  const lines = marks.reduce((n, m) => n + Number(/\+(\d+) lines/.exec(m[0])?.[1] ?? 0), 0), breaks = whole.split("\n").length - 1;
  const counted = /\+\d+ lines/.test(shown);
  if (parts.every((p) => !p)) return !counted || Math.abs(lines - breaks) <= marks.length;
  if (!all.startsWith(parts[0]!) || lines > breaks + marks.length) return false;
  let at = parts[0]!.length;
  for (const [i, p] of parts.slice(1).entries()) {
    // Every mark stands for something, and what stands behind the last one is the end.
    if (++at > all.length) return false;
    const where = !p ? at : i === parts.length - 2 ? (all.endsWith(p) ? all.length - p.length : -1) : all.indexOf(p, at);
    if (where < at) return false;
    at = where + p.length;
  }
  return true;
}
/** What the conversation has of a message is this one. It has no paths of pictures, and of a very long one only the beginning; one
 *  without words comes from a guest as "Look at this picture." */
export function isIt(got: string, whole: string): boolean {
  // Pictures go by their whole path. Spaces say nothing: the prompt breaks lines, and a guest's "@" is typed with one behind it.
  const tight = (t: string) => t.replace(/\[Image #\d+\]/g, "").replace(PICTURES, "").replace(/\s+/g, "");
  const a = tight(got), b = tight(whole);
  return a === b || (a.length > 5000 && b.startsWith(a)) || (!b && /^Lookat(thispicture|thesepictures)\.$/.test(a));
}
/** Is what Stop took back the last one from here, sent `ago` ms before? */
export function isMine(b: Back, whole: string, ago: number): boolean {
  if (b.from) return false;
  // The conversation has it, and never offers one that was answered: then it decides, not what looks alike.
  if (b.known) return isIt(b.text, whole) && ago < (plain(whole) ? 600_000 : 60_000);
  // A mark for a paste is all there is to go by.
  return showsIt(b.shown, whole) && ago < (b.shown.includes("[Pasted text #") ? 600_000 : 60_000);
}
/** Stopped before it was answered: what goes back into the box, and it is no longer on its way. Null: it is another's, and stands in the chat. */
export function givenBack(name: string, b: Back, now = Date.now()): string | null {
  const all = sent.get(name) ?? [];
  // The last one, or the last few together.
  for (let k = 1; k <= all.length; k++) {
    const run = all.slice(-k);
    if (!isMine(b, run.map((w) => w.whole).join("\n"), now - run[0]!.at)) continue;
    sent.set(name, all.slice(0, -k));
    setWays(name, (ways.get(name) ?? []).filter((w) => !run.some((r) => r.id === w.id)));
    addPics(name, run.flatMap((w) => w.pics));
    return run.map((w) => w.text).filter(Boolean).join("\n");
  }
  // Only a mark for a paste that nobody here knows: that is no text.
  return b.from || (!b.known && /^\[Pasted text #[^\]]*\]$/.test(b.shown)) ? null : b.cut ? `${b.text}\n${t.cutHere}` : b.text;
}
/** Those still on their way, for the chat and the queue as they are: as many as came in no longer are. Nor is one after half a minute:
 *  something else became of it, and the chat says what. Asked while drawing: a moment later, the message would stand there twice. */
export function stillOnWay(all: OnWay[], items: Item[], queue: string[], now = Date.now()): OnWay[] {
  const words = plain;
  // Gemini cuts a long one in its queue, and reads all of the queue as one message.
  const has = (q: string, w: OnWay) => words(q) === words(w.text) || (q.endsWith("...") && q.length > 23 && words(w.text).startsWith(words(q.slice(0, -3))));
  const left = all.filter((w, i) => {
    const said = items.slice(w.after).filter((x) => x.kind === "you" && !x.from) as Extract<Item, { kind: "you" }>[];
    return now - w.at < 30_000 && items.length >= w.after && !queue.some((q) => has(q, w)) && said.length <= i && !(w.queued && said.some((x) => words(x.text).includes(words(w.text))));
  });
  return left.length < all.length ? left : all;
}
export function arrived(name: string, items: Item[], queue: string[]) {
  lengths.set(name, items.length);
  const all = ways.get(name);
  if (!all) return;
  const left = stillOnWay(all, items, queue);
  if (left.length < all.length) setWays(name, left);
}
export const useSending = (name: string) => useSyncExternalStore(listen, () => sending.has(name));

/** A command from a button: what you are writing stays where it is. */
export async function sendCommand(name: string, command: string, working: boolean): Promise<void> {
  const back = went(name, command, false, working);
  await bridge.send(name, command).catch((e) => (back(), Promise.reject(e)));
}

/** Send it; on failure it comes back. False when there was nothing to send, or it is on its way.
 *  `now`: Claude is at work and reads it at once, with whatever waits in its queue. */
export async function sendDraft(sentTo: string, now = false, agent: Agent = "other", working = false): Promise<boolean> {
  const name = sentTo;
  const text = draft(name);
  const going = picsOf(name);
  if ((!text.trim() && !going.length) || sending.has(name)) return false;
  sending.add(name);
  changed();
  const whole = withPaths(text.trim(), going.map((p) => p.path));
  const command = agent === "claude" ? asCommand(whole) : null;
  // Gemini and ChatGPT write nothing down about their own commands: what they do is their menu, and there is nothing to wait for.
  const silent = leavesNothing(agent, asCommand(whole)?.name ?? "");
  const way: OnWay = { id: ++last, text: whole, at: Date.now(), after: lengths.get(name) ?? 0, queued: working && !now };
  if (!command && !silent) (setWays(name, [...(ways.get(name) ?? []), way]), sent.set(name, [...(sent.get(name) ?? []).filter((w) => way.at - w.at < 600_000).slice(-9), { id: way.id, text, whole, pics: going, at: way.at }]));
  const back = command ? went(name, command.input, command.shell, working) : () => setWays(nameNow(name), (ways.get(nameNow(name)) ?? []).filter((w) => w.id !== way.id));
  // It leaves the box as it comes into the chat, in one picture. If it doesn't get there it is back, before what was typed since.
  setDraft(name, "");
  void play("sent");
  for (const p of going) removePic(name, p.path);
  const again = () => {
    back();
    const name = nameNow(sentTo);
    sent.set(name, (sent.get(name) ?? []).filter((w) => w.id !== way.id));
    setDraft(name, [text, draft(name)].filter(Boolean).join("\n"));
    addPics(name, going);
  };
  try {
    // A command waits for its turn: "now" is for messages.
    await (now && !command && !silent ? bridge.sendNow : bridge.send)(name, whole).catch((e) => (again(), Promise.reject(e)));
    return true;
  } finally {
    sending.delete(nameNow(name));
    changed();
  }
}
