import { useSyncExternalStore } from "react";
import { bridge } from "./bridge";
import { t } from "./words";
import type { Agent, Ai, Item } from "./types";

/** What Claude Code takes for a command: "! ls" runs in the shell, "/context" is its own. A path ("/home/me") is neither. */
export function asCommand(text: string): { shell: boolean; name: string; input: string } | null {
  const s = text.trim();
  // As its transcript has it, so the two can be told to be the same.
  if (/^!\s*\S/.test(s)) return { shell: true, name: "!", input: `! ${s.slice(1).trim()}` };
  const m = /^(\/[\w:-]+)(?:\s+([\s\S]*))?$/.exec(s);
  return m && { shell: false, name: m[1]!, input: [m[1], m[2]].filter(Boolean).join(" ") };
}

export interface Cmd { name: string; takes: string; what: string; skill: boolean; /** An emoji: this is what is put in. */ sign?: string }
const own = (list: typeof t.commands): Cmd[] => list.map(([name, takes, what]) => ({ name, takes, what, skill: false }));
const OWN = own(t.commands), AGY = own(t.geminiCommands), CODEX = own(t.chatgptCommands);
/** Gemini's and Codex's own leave nothing in the conversation; a skill does, as the message it is. */
export const leavesNothing = (agent: Agent, command: string) => (agent === "gemini" ? AGY : agent === "chatgpt" ? [...CODEX, { name: "!" }] : []).some((c) => c.name === command);

let all: Record<Ai, Cmd[]> = { claude: OWN, gemini: AGY, chatgpt: CODEX };
let asked = 0;
const told = new Set<() => void>();
/** The agent's commands worth having in a chat, then its skills that are on. The list is not complete: any other can be typed. */
export function useCommands(open: boolean, agent: Ai): Cmd[] {
  const list = useSyncExternalStore((f) => (told.add(f), () => void told.delete(f)), () => all);
  if (open && Date.now() - asked > 30_000) {
    asked = Date.now();
    void bridge.skills().then(({ groups }) => {
      const mine = (own: Cmd[], skills: Cmd[]) => [...own, ...skills.filter((s) => !own.some((c) => c.name === s.name))];
      // Codex calls a skill with a "$".
      const theirs = (kind: "gemini" | "chatgpt", sign: string) => groups.filter((g) => g.kind === kind).flatMap((g) => g.skills.map((s) => ({ name: `${sign}${s.name}`, takes: "", what: s.description, skill: true })));
      const skills = groups.filter((g) => g.kind !== "gemini" && g.kind !== "chatgpt").flatMap((g) => (g.on ? g.skills.filter((s) => s.on).map((s) => ({ name: `/${g.kind === "yours" || s.name.includes(":") ? "" : g.kind === "synced" ? "anthropic-skills:" : `${g.title}:`}${s.name}`, takes: "", what: s.description, skill: true })) : []));
      all = { claude: mine(OWN, skills), gemini: mine(AGY, theirs("gemini", "/")), chatgpt: mine(CODEX, theirs("chatgpt", "$")) };
      told.forEach((f) => f());
    }, () => {});
  }
  return list[agent];
}

/** For "/mo": what starts so, then a skill whose own name does ("/x:mo…"), then what has it somewhere. */
export function suggest(typed: string, list: Cmd[]): Cmd[] {
  const q = typed.slice(1).toLowerCase();
  if (!q) return list;
  const rank = ({ name, what }: Cmd) => {
    const n = name.slice(1).toLowerCase();
    return n === q ? 0 : n.startsWith(q) ? 1 : n.split(":").at(-1)!.startsWith(q) ? 2 : n.includes(q) ? 3 : q.length > 2 && what.toLowerCase().includes(q) ? 4 : 9;
  };
  return list.map((c) => [rank(c), c] as const).filter(([r]) => r < 9).sort((a, b) => a[0] - b[0]).map(([, c]) => c);
}

/** A command on its way. Claude Code writes a "!" down only when it has ended, and nothing at all while a menu is open:
 *  until then this is what you see of it. `base`: so many commands the chat had, with the ones sent before this one. `length`:
 *  its place in the chat, which it keeps when it leaves nothing written. */
export interface Going { id: number; input: string; shell: boolean; at: number; base: number; length: number; queued: boolean; end: End | null }
/** How it ended, when nothing is written down about it: many menus leave no trace. */
export type End = "stopped" | "closed" | "chosen" | "nothing";
const NONE: Going[] = [];
const going = new Map<string, Going[]>();
const chats = new Map<string, { commands: number; length: number }>();
const listeners = new Set<() => void>();
const set = (name: string, list: Going[]) => {
  if (list.length) going.set(name, list);
  else if (!going.delete(name)) return;
  listeners.forEach((f) => f());
};
export const goingIn = (name: string) => going.get(name) ?? NONE;
export const useGoing = (name: string) => useSyncExternalStore((f) => (listeners.add(f), () => void listeners.delete(f)), () => goingIn(name));

let last = 0;
/** Before it is sent, so it is there at once. Gives back how to take it away again, for when sending fails. */
export function went(name: string, input: string, shell: boolean, queued: boolean): () => void {
  const before = goingIn(name).map((g): Going => (slow(g, false) ? { ...g, end: "nothing" } : g));
  const chat = chats.get(name) ?? { commands: 0, length: 0 };
  const g: Going = { id: ++last, input, shell, at: Date.now(), base: chat.commands + before.filter((x) => !x.end).length, length: chat.length, queued, end: null };
  set(name, [...before, g]);
  return () => set(name, goingIn(name).filter((x) => x.id !== g.id));
}
export function ended(name: string, end: End) {
  // One in Claude's queue has not begun.
  if (goingIn(name).some((g) => !g.end && !g.queued)) set(name, goingIn(name).map((g) => (g.queued || g.end ? g : { ...g, end })));
}

/** Those that waited in Claude's queue and are out of it: this is their place, and their time. */
export const began = (name: string) => goingIn(name).some((g) => g.queued) && set(name, goingIn(name).map((g) => (g.queued ? { ...g, queued: false, at: Date.now(), length: chats.get(name)?.length ?? g.length } : g)));
/** Another session is shown: when you come back, the chat may be read from another point. */
export const leave = (name: string) => goingIn(name).some((g) => g.end) && set(name, goingIn(name).filter((g) => !g.end));

/** The chat as it is now: what has come back is no longer on its way. A shorter chat is a new one (/clear). */
export function came(name: string, items: Item[]) {
  const commands = items.reduce((n, i) => n + (i.kind === "command" ? 1 : 0), 0);
  chats.set(name, { commands, length: items.length });
  const left = goingIn(name).filter((g) => items.length >= g.length && (g.end ? !items.slice(g.length).some((i) => i.kind === "command" && i.input === g.input) : commands <= g.base));
  if (left.length !== goingIn(name).length) set(name, left);
}
/** Nothing came back: some commands only do something on Claude's own screen. */
export const slow = (g: Going, busy: boolean) => !g.shell && !g.queued && !g.end && !busy && Date.now() - g.at > 10_000;

/** The keys a menu takes, from its last line: "↑/↓ to navigate · s to use this session only · esc to cancel", or Gemini's "Keyboard: ↑/↓ Navigate  enter Select". Esc is Close, and
 *  "/" wants to be typed after. */
export function menuKeys(hint: string): { keys: string[]; label: string }[] {
  const NAMES: Record<string, string> = { "↑": "up", "↓": "down", "←": "left", "→": "right", enter: "enter", space: "space", tab: "tab" };
  return hint.replace(/^Keyboard: /, "").split(/ · |\s{2,}/).flatMap((part) => {
    const m = /^(\S+) (to )?(.+)$/.exec(part.trim());
    // Gemini's "k Kill Task" is a letter that ends something: in the terminal.
    if (!m || /^esc$/i.test(m[1]!) || (!m[2] && /^[a-z]$/.test(m[1]!))) return [];
    const keys = m[1]!.split("/").map((k) => NAMES[k.toLowerCase()] ?? (/^[a-z]$/.test(k) ? k : ""));
    return keys.length && keys.every(Boolean) ? [{ keys, label: m[3]! }] : [];
  });
}
