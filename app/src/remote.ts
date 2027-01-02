import type { Bridge } from "./bridge";
import type { Back } from "./drafts";
import type { ChatEvent, Limits, Mode, QuestionEvent, Row, Sessions, Shown } from "./types";

/** What a guest may do in a session (remote/src/rights.rs). The owner's side says no by itself; this only keeps a button from lying. */
export type Can = "see" | "write" | "answer" | "approve" | "run" | "files" | "pages";
export interface Page { port: number; plan: boolean }
export type GuestRow = Row & { can: Can[]; pages?: Page[]; /** Whose account writing there would use, when the owner hasn't opened it. */ account?: "chatgpt" | null };
export type Line = { line: "calling" } | { line: "wait"; words: string } | { line: "on" } | { line: "off"; refused: boolean };
type Tell =
  | { list: { list: Sessions } } | { chat: { n: number; chat: ChatEvent } } | { question: { n: number; question: QuestionEvent["question"] } }
  | { mode: { n: number; mode: Mode | null } } | { done: { id: number; ok: unknown; error: string | null } } | { wait: object } | { over: object } | { here: object };

/** Asked by the guest's own page, beside what the bridge has. Set by the bridge. */
export const extra: { begin: (project: string, name: string) => Promise<string>; again: (name: string) => Promise<null>; saved: (where: string) => void; wish: (name: string, what: Can) => Promise<null> } = { begin: () => Promise.reject(""), again: () => Promise.reject(""), saved: () => {}, wish: () => Promise.reject("") };

/** What the guest's own program says about lending this computer (remote/src/lend.rs). */
export interface Lent {
  set: { on: boolean; until: number | null; projects: string[]; apart: boolean; cores: number; memory_gb: number; disk_gb: number; minutes: number; charging: boolean; gaming: boolean };
  on: boolean; tested: boolean; asked: string[]; log: string;
  runs: { project: string; command: string; by: string; since: number; out: string } | null;
  last: { project: string; command: string; code: number | null; why: string | null; at: number } | null;
}
export interface Tried { held: boolean; tries: { what: string; held: boolean }[]; packages: boolean }

/** The line to the owner, as the program (or the fake) has it. */
export interface Wire {
  join(invite: string): Promise<void>;
  ask(ask: object): Promise<void>;
  leave(): Promise<void>;
  /** In this computer's browser. */
  page(name: string, port: number): Promise<string>;
  /** Into this computer's downloads; where it is then. */
  save(name: string, data: string): Promise<string>;
  /** "state", "test", or a change of the guest's own switches. */
  lend(what: unknown): Promise<unknown>;
  onLend(f: () => void): () => void;
  onLine(f: (l: Line) => void): () => void;
  onTell(f: (t: Tell) => void): () => void;
}

const INVITE = "remote-invite";
export const invite = () => localStorage.getItem(INVITE);
export const keepInvite = (i: string | null) => (i ? localStorage.setItem(INVITE, i) : localStorage.removeItem(INVITE));
/** This window shows somebody else's sessions. */
export const isGuest = () => new URLSearchParams(location.search).has("remote");
export const goGuest = (on: boolean) => {
  const q = new URLSearchParams(location.search);
  if (on) q.set("remote", "");
  else q.delete("remote");
  location.search = q.toString();
};

let line: Line = { line: "calling" };
const listeners = new Set<() => void>();
export const lineNow = () => line;
export const onLine = (f: () => void) => (listeners.add(f), () => void listeners.delete(f));

/** The same page, another program behind it: what it asks goes to the owner. The window, the microphone and links stay this computer's. */
export function overTheLine(own: Bridge, wire: Wire): Bridge {
  let id = 0, n = 0, sessions: Sessions | null = null, open: string | null = null;
  const waiting = new Map<number, { ok: (v: never) => void; no: (e: string) => void }>();
  const lists = new Set<(s: Sessions) => void>(), chats = new Set<(c: ChatEvent) => void>(), questions = new Set<(q: QuestionEvent) => void>(), modes = new Set<(m: { session: string; mode: Mode | null }) => void>(), limits = new Set<(l: Limits) => void>();
  const used = () => (sessions as (Sessions & { limits?: Limits | null }) | null)?.limits ?? { claude: null, gemini: null, chatgpt: null };
  const shown = new Map<string, string>();
  const put = <T>(ask: (id: number) => object) =>
    new Promise<T>((ok, no) => {
      const i = ++id;
      waiting.set(i, { ok, no });
      wire.ask(ask(i)).catch((e) => (waiting.delete(i), no(String(e))));
    });
  const act = <T>(name: string, what: object) => put<T>((id) => ({ do: { id, name, what } }));
  extra.begin = (project, name) => put((id) => ({ new: { id, project, name } }));
  extra.again = (name) => act(name, { restart: {} });
  extra.wish = (name, what) => put((id) => ({ wish: { id, name, what } }));
  const pick = (name: string) => (open = name, wire.ask({ open: { name, n } }).catch(() => {}));
  wire.onLine((l) => {
    line = l;
    // What went out on the line before gets no answer on this one: without an end to it, that session could never be written to again.
    if (l.line !== "on") for (const [i, w] of [...waiting]) (waiting.delete(i), w.no("The connection broke. It may not have arrived."));
    // Another line: what was open is asked for again, from its beginning.
    if (l.line === "on" && open) (n++, void pick(open), lost.forEach((f) => f(n)));
    listeners.forEach((f) => f());
  });
  wire.onTell((m) => {
    if ("list" in m) (sessions = m.list.list), lists.forEach((f) => f(sessions!)), limits.forEach((f) => f(used()));
    else if ("chat" in m) m.chat.n === n && chats.forEach((f) => f(m.chat.chat));
    else if ("question" in m) m.question.n === n && questions.forEach((f) => f({ session: open!, question: m.question.question }));
    else if ("mode" in m) m.mode.n === n && modes.forEach((f) => f({ session: open!, mode: m.mode.mode }));
    else if ("done" in m) {
      const w = waiting.get(m.done.id);
      waiting.delete(m.done.id);
      if (m.done.error !== null) w?.no(m.done.error);
      else w?.ok(m.done.ok as never);
    }
  });
  const no = () => Promise.reject("Only the owner can do that.");
  const none = () => () => {};
  const backs = new Set<(d: { session: string; back: Back }) => void>();
  return {
    ...own,
    sessions: () => Promise.resolve(sessions),
    select: async (name) => (n++, await pick(name), n),
    send: (name, text) => act(name, { say: said(text) }),
    sendNow: (name, text) => act(name, { say: { ...(text ? said(text) : { text: "", pics: [] }), now: true } }),
    arrange: no, groupSay: no, menuChoose: no, menuKey: no, menuClose: no, startSession: no, renameSession: no, stopSession: no, restartSession: no,
    removeSession: no, restoreSessions: no, letGo: no, letBe: no, askSend: no, handOver: no, openTerminal: no, termOpen: no, termInput: no, termResize: no, termDrawn: no, termClose: no, expandFolder: no, folders: no, browse: no, suggestName: no, skills: no, screen: no, setHooks: no, setSkill: no, setPlugin: no, makeFolder: no,
    askPlan: () => Promise.resolve(null), made: () => Promise.resolve([]), talks: () => Promise.resolve(null), past: () => Promise.resolve([]),
    // What it took back of yours comes with the answer; an owner of before 0.1.50 says nothing.
    interrupt: (name) => act<{ back: Back } | null>(name, { interrupt: {} }).then((r) => void (r?.back && backs.forEach((f) => f({ session: name, back: r.back })))),
    answer: (name, q, i) => act(name, { answer: { text: q.text, key: q.choices[i]!.key, label: q.choices[i]!.label } }),
    answerText: (name, q, answer, index) => (answer === null ? no() : act(name, { answer_text: { text: q.text, answer, ...(index === undefined ? {} : { label: q.choices[index]!.label }) } })),
    workStop: (name, which) => act(name, { stop: { what: which.what, of: which.id } }),
    helperSay: (name, of, text) => act(name, { helper_say: { of, text } }),
    agentChat: (name, of, fresh) => act(name, { helper_chat: { of, fresh } }),
    jobOutput: (name, of) => act(name, { output: { of } }),
    savePicture: async (bytes) => PIC + (await act<string>(open!, { picture: { data: await small(bytes) } })),
    onDrop: none, // their paths mean nothing over there
    // Asked for once, not followed: every look would send all of it again.
    fileStamp: (path) => Promise.resolve(shown.get(path) ?? ""),
    showFile: async (path) => {
      const s = await act<Shown & { data: string | null }>(open!, { file: { path } });
      shown.set(s.path, s.stamp);
      const image = s.data && s.kind === "image" ? `data:image/${/\.(\w+)$/.exec(s.name)?.[1]?.toLowerCase().replace("jpg", "jpeg")};base64,${s.data}` : null;
      // A PDF has no address here that the window may open: it can be saved.
      return { ...s, kind: s.kind === "page" || (s.kind === "image" && !image) ? "text" : s.kind === "pdf" ? "other" : s.kind, served: image };
    },
    // The stamp that comes behind it is no part of the picture: after a # it is left out.
    servedUrl: (served) => `${served}#`,
    onSessions: (f) => (lists.add(f), () => void lists.delete(f)),
    onChat: (f) => (chats.add(f), () => void chats.delete(f)),
    onQuestion: (f) => (questions.add(f), () => void questions.delete(f)),
    setMode: (name, to) => act(name, { mode: { to } }).then(() => ({ mode: to!, found: true })),
    onMode: (f) => (modes.add(f), () => void modes.delete(f)),
    // There is nothing of theirs to open here: it is saved, and where is said.
    openOutside: async (path) => {
      const f = await act<{ name: string; data: string }>(open!, { get: { path } });
      extra.saved(await wire.save(f.name, f.data));
    },
    onMenu: none, onDraft: none,
    onBack: (f) => (backs.add(f), () => void backs.delete(f)),
    onLimits: (f) => (limits.add(f), () => void limits.delete(f)),
    limits: () => Promise.resolve(used()),
  };
}
const PIC = "guest-picture:";
const said = (text: string) => {
  const lines = text.split("\n"), pics = lines.filter((l) => l.startsWith(PIC));
  return { text: lines.filter((l) => !l.startsWith(PIC)).join("\n").trim() || "Look at this picture.", pics: pics.map((p) => p.slice(PIC.length)) };
};
/** A chat has to be taken from its beginning, under this number. */
const lost = new Set<(n: number) => void>();
export const onLost = (f: (n: number) => void) => (lost.add(f), () => void lost.delete(f));

/** The line is narrow: at most 1600 px, as JPEG. */
async function small(bytes: Uint8Array): Promise<string> {
  const b = await createImageBitmap(new Blob([bytes as Uint8Array<ArrayBuffer>]));
  const k = Math.min(1, 1600 / Math.max(b.width, b.height));
  const c = document.createElement("canvas");
  c.width = Math.round(b.width * k);
  c.height = Math.round(b.height * k);
  const g = c.getContext("2d")!;
  g.fillStyle = "#fff";
  g.fillRect(0, 0, c.width, c.height);
  g.drawImage(b, 0, 0, c.width, c.height);
  return c.toDataURL("image/jpeg", 0.85).split(",")[1]!;
}

// ---------------------------------------------------------------------------
// The owner's side: what Settings > Remote changes.
// ---------------------------------------------------------------------------

export type Of = { session: { name: string; cwd: string } } | { project: { name: string } };
export interface Remote {
  on: boolean; until: number | null; away: "wait" | "go"; full_until: number | null; /** The guest decides like the owner; no `until`: until it is ended. */ trust?: { until: number | null } | null;
  /** `knew`: of a project, the sessions that were there. Missing: later ones are shared too. */
  shares: { of: Of; can: Can[]; knew?: string[] }[]; private: string[]; new_in?: string[]; /** Folders whose files may go to the guest's computer. */ lend?: string[]; /** Folders under git that sessions work in. */ tops?: string[]; folders?: string[]; limits?: boolean; /** They may write in ChatGPT sessions, on the owner's account. */ chatgpt?: boolean; wishes?: { name: string; what: Can }[]; kept?: { at: number; name: string; what: string }[];
  sessions: { name: string; cwd: string; project: string | null; free: boolean; can: Can[]; private: boolean }[];
  projects: string[]; guest: { name: string; key: string } | null; state: Here; invite: string;
}
export interface Here { online: boolean; here: boolean; since: number | null; at: string | null; waiting: [key: string, words: string] | null; helper?: { on: boolean; apart: boolean; busy: boolean; projects: string[]; cores: number; memory_gb: number } | null }
export interface Glance { on: boolean; full_until?: number | null; trust?: { until: number | null } | null; wishes?: number; lend?: string[]; runs: boolean; guest: { name: string } | null; state: Here | null }
export type Ctl =
  | { do: "state" | "off" | "refuse" | "forget" } | { do: "on"; hours?: number } | { do: "give"; of: Of; can: Can[] } | { do: "take"; of: Of }
  | { do: "wish_no"; name: string; what: Can } | { do: "new" | "later"; project: string; on: boolean } | { do: "limits" | "chatgpt"; on: boolean } | { do: "lend"; dir: string; on: boolean } | { do: "kept"; at: number } | { do: "private"; name: string; on: boolean } | { do: "away"; away: "wait" | "go" } | { do: "full"; hours: number } | { do: "trust"; on: boolean; hours?: number } | { do: "allow"; key: string; name: string };
