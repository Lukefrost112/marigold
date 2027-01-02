import { Channel, invoke } from "@tauri-apps/api/core";
import type { Back } from "./drafts";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type { Ai, Setup, AgentChat, AskPlan, Change, ChatEvent, Folders, Found, Limits, Listing, Mode, Past, Printed, Question, MenuEvent, OpenMenu, QuestionEvent, Sessions, Shown, Skills, Stamp, Turned, Which, Update, Talk, Got } from "./types";
import { isGuest, overTheLine, type Ctl, type Glance, type Remote, type Wire } from "./remote";

export interface Note { name: string; kind: "needs" | "stopped" | "finished"; text: string }
/** Everything the page asks of the program behind it. */
export interface Bridge {
  sessions(): Promise<Sessions | null>;
  /** `have`: what the page still has of its chat. */
  select(name: string, have: Stamp | null): Promise<number>;
  send(name: string, text: string): Promise<void>;
  /** What is in Claude's queue goes to it now, `text` (may be empty) with it. */
  sendNow(name: string, text: string): Promise<void>;
  /** Move, pin, colour, group. */
  arrange(change: Change): Promise<void>;
  /** `~/x` as a full path; throws when there is no such folder. */
  expandFolder(folder: string): Promise<string>;
  answer(name: string, question: Question, index: number): Promise<void>;
  /** In your own words; null goes back to the choices. */
  /** `index`: the choice that is a field, where there are others to choose. */
  answerText(name: string, question: Question, text: string | null, index?: number): Promise<void>;
  interrupt(name: string): Promise<void>;
  screen(name: string): Promise<string>;
  openLink(url: string): Promise<void>;
  hideBar(): Promise<void>;
  /** What it asked at the end of its answer needs no reply. */
  letBe(name: string): Promise<void>;
  /** Say it in the corner of the screen. */
  notify(news: Note): Promise<void>;
  /** The notification window: what is new, how high it is now, and one that was pressed. */
  notes(): Promise<Note[]>;
  noteSize(height: number): Promise<void>;
  noteOpen(name: string): Promise<void>;
  onNote(f: () => void): () => void;
  /** Go to this session: its notification was pressed. */
  onGo(f: (name: string) => void): () => void;
  /** A file named in the conversation; `cwd` is the session's folder. */
  showFile(path: string, cwd: string): Promise<Shown>;
  /** Changes when the file does; null when it is gone. */
  fileStamp(path: string): Promise<string | null>;
  openOutside(path: string): Promise<void>;
  /** Where the side panel loads a served file from; another `n` is another process. */
  servedUrl(served: string, n?: number): string;
  /** Your own shell. `out` gets raw output, then the exit code. */
  termOpen(cwd: string, cols: number, rows: number, out: (e: Uint8Array | number) => void): Promise<number>;
  termInput(id: number, text: string): Promise<void>;
  termResize(id: number, cols: number, rows: number): Promise<void>;
  termDrawn(id: number, bytes: number): Promise<void>;
  termClose(id: number): Promise<void>;
  window(what: "minimize" | "maximize" | "close"): Promise<void>;
  onMaximized(f: (on: boolean) => void): () => void;
  /** Start recording the microphone (in the program, not the page). `words`: names Whisper should know how to spell. */
  voiceStart(words: string, language: string): Promise<void>;
  /** Stop; with `keep`, what was said as text (empty: nothing to write down). */
  voiceStop(keep: boolean): Promise<string>;
  /** Ctrl+Alt+Space held down (true), then let go (false). */
  onTalk(f: (down: boolean) => void): () => void;
  /** How loud, 0 to 1, about 15 times a second while it listens. */
  onVoiceLevel(f: (level: number) => void): () => void;
  /** Whisper is starting: the first time takes seconds. */
  onVoiceWarming(f: () => void): () => void;
  /** Everything heard so far, about every second while somebody talks. The end of it may still change. */
  onVoiceWords(f: (text: string) => void): () => void;
  /** It can't be written down at all, and the recording has stopped. */
  onVoiceTrouble(f: (why: string) => void): () => void;
  /** Pinned and recent folders. */
  folders(): Promise<Folders>;
  /** Past conversations, newest first. */
  past(): Promise<Past[]>;
  /** The session itself, in the system's own terminal window. */
  openTerminal(name: string): Promise<void>;
  /** What every session made and changed, the newest first. */
  made(): Promise<Found[]>;
  /** What the sessions said to each other, the newest last, and its stamp; null when that is still `have`. */
  talks(have: string | null): Promise<[string, Talk[]] | null>;
  /** Yours, from the group chat, to these; `stop`: everybody stops, and `text` is only what the chat shows. */
  groupSay(names: string[], text: string, stop: boolean): Promise<Got[]>;
  /** What is in a folder, or in the nearest one above it that is there. */
  browse(folder: string): Promise<Listing>;
  /** A new folder; its full path. */
  makeFolder(path: string): Promise<string>;
  suggestName(folder: string): Promise<string>;
  /** Start a session; its name back. `latest`: continue the newest conversation in the folder. */
  startSession(name: string, folder: string, agent: Ai, resume: string | null, latest: boolean): Promise<string>;
  limits(): Promise<Limits>;
  onLimits(f: (l: Limits) => void): () => void;
  setup(): Promise<Setup>;
  /** Let Claude Code report to Marigold, or stop that. */
  setHooks(on: boolean): Promise<string>;
  /** Every skill Claude Code can load, grouped. */
  skills(): Promise<Skills>;
  /** Turn one of your skills on or off (skillOverrides in ~/.claude/settings.json). */
  setSkill(name: string, on: boolean): Promise<void>;
  /** Turn a marketplace plugin on or off (enabledPlugins). */
  setPlugin(id: string, on: boolean): Promise<void>;
  /** A pasted picture: saved where Claude can open it; its Linux path back. */
  savePicture(bytes: Uint8Array): Promise<string>;
  /** Files dropped on the window (their Windows paths), or null while something is dragged over it / false when it leaves. */
  onDrop(f: (paths: string[] | boolean) => void): () => void;
  /** A message to a running subagent, typed into its own view in Claude. */
  helperSay(session: string, id: string, text: string): Promise<void>;
  /** Stop one subagent, workflow or background command; the session goes on. */
  workStop(session: string, which: Which): Promise<void>;
  /** What a background command has printed; null when that isn't known. */
  jobOutput(session: string, id: string): Promise<Printed | null>;
  /** One subagent's conversation; `fresh` when its panel opens. Null: it's gone from the session. */
  agentChat(session: string, agent: string, fresh: boolean): Promise<AgentChat | null>;
  /** Ask the other agent: null when there's nobody to ask (exited, or a plain program). */
  askPlan(source: string): Promise<AskPlan | null>;
  /** [where it went, what happened in words]. `target` null: a new session. */
  askSend(source: string, agent: string, target: string | null, text: string): Promise<[string, string]>;
  /** Its work to a new session of another agent: [the new name, what happened in words]. `next`: what that one should do. */
  handOver(source: string, agent: string, next: string): Promise<[string, string]>;
  /** The session menu: the new name back from rename. */
  renameSession(name: string, to: string): Promise<string>;
  stopSession(name: string): Promise<void>;
  /** `plan`: Claude in plan mode, which a session has only when it was started in it. */
  restartSession(name: string, plan?: boolean): Promise<void>;
  /** What could not be opened again, a line each. */
  restoreSessions(): Promise<string | null>;
  letGo(): Promise<void>;
  removeSession(name: string): Promise<void>;
  /** The small bar was shown or hidden. */
  onBar(f: (on: boolean) => void): () => void;
  onSessions(f: (s: Sessions) => void): () => void;
  onChat(f: (c: ChatEvent) => void): () => void;
  onQuestion(f: (q: QuestionEvent) => void): () => void;
  /** What it may do without asking; null when its screen doesn't say. And to another one, or (null) the next. */
  onMode(f: (m: { session: string; mode: Mode | null }) => void): () => void;
  setMode(name: string, to: Mode | null): Promise<Turned>;
  /** A menu that a command opened: which one is open, a choice in it (`once`: for this session only), a key for it (what it
   *  looks like then), and out of it. */
  onMenu(f: (m: MenuEvent) => void): () => void;
  /** What an agent put back into its prompt (Gemini's /rewind): it belongs in the message box. */
  onDraft(f: (d: { session: string; text: string }) => void): () => void;
  /** Stop took a message back that was not answered yet. */
  onBack(f: (d: { session: string; back: Back }) => void): () => void;
  menuChoose(name: string, question: Question, index: number, once: boolean): Promise<void>;
  menuKey(name: string, key: string, hint: string): Promise<OpenMenu | null>;
  menuClose(name: string): Promise<void>;
  /** Remote mode, the owner's side: one change (or none), and how everything is now; and a quick look, for all the time. */
  remote(what: Ctl): Promise<Remote>;
  /** A project's files as they would go to the guest's computer. */
  remoteFiles(dir: string): Promise<{ dir: string; files: string[]; bytes: number; stay: string[]; /** Too big to go as a whole. */ part?: boolean }>;
  glance(): Promise<Glance>;
  /** This window's version, and the newer one that is installed and waits. `get`: look for one, and install it. */
  update(get: boolean): Promise<Update>;
  reopen(): Promise<void>;
}

/** `here`: only what is meant for this window. Without it, what is sent to the other one comes too. */
function on<T>(name: string, f: (v: T) => void, here = false): () => void {
  const off = listen<T>(name, (e) => f(e.payload), here ? { target: getCurrentWebviewWindow().label } : undefined);
  return () => void off.then((g) => g());
}

const tauri: Bridge = {
  sessions: () => invoke("sessions"),
  select: (name, have) => invoke("select", { name, have }),
  send: (name, text) => invoke("send", { name, text }),
  sendNow: (name, text) => invoke("send_now", { name, text }),
  arrange: (change) => invoke("arrange", { change }),
  expandFolder: (folder) => invoke("expand_folder", { folder }),
  answer: (name, question, index) => invoke("answer", { name, question, index }),
  answerText: (name, question, text, index) => invoke("answer_text", { name, question, text, index }),
  interrupt: (name) => invoke("interrupt", { name }),
  screen: (name) => invoke("screen", { name }),
  openLink: (url) => invoke("open_link", { url }),
  hideBar: () => invoke("hide_bar"),
  letBe: (name) => invoke("let_be", { name }),
  notify: (news) => invoke("notify", { news }),
  notes: () => invoke("notes"),
  noteSize: (height) => invoke("note_size", { height }),
  noteOpen: (name) => invoke("note_open", { name }),
  onNote: (f) => on("note", () => f()),
  onGo: (f) => on("go", f),
  showFile: (path, cwd) => invoke("show_file", { path, cwd }),
  fileStamp: (path) => invoke("file_stamp", { path }),
  openOutside: (path) => invoke("open_outside", { path }),
  servedUrl: (served, n = 0) => (navigator.userAgent.includes("Windows") ? `http://artifact${n % 4}.localhost/` : `artifact${n % 4}://localhost/`) + served,
  termOpen: (cwd, cols, rows, out) => {
    const channel = new Channel<ArrayBuffer | number>();
    channel.onmessage = (m) => out(typeof m === "number" ? m : new Uint8Array(m));
    return invoke("term_open", { cwd, cols, rows, out: channel });
  },
  termInput: (id, text) => invoke("term_input", { id, text }),
  termResize: (id, cols, rows) => invoke("term_resize", { id, cols, rows }),
  termDrawn: (id, bytes) => invoke("term_drawn", { id, bytes }),
  termClose: (id) => invoke("term_close", { id }),
  window: (what) => invoke("window", { what }),
  folders: () => invoke("folders"),
  savePicture: (bytes) => invoke("save_picture", bytes),
  onDrop: (f) => {
    let off: (() => void) | undefined;
    let gone = false;
    void import("@tauri-apps/api/webview").then(({ getCurrentWebview }) =>
      getCurrentWebview().onDragDropEvent((e) => f(e.payload.type === "drop" ? e.payload.paths : e.payload.type !== "leave")).then((u) => (gone ? u() : (off = u))),
    );
    return () => ((gone = true), off?.());
  },
  agentChat: (session, agent, fresh) => invoke("agent_chat", { session, agent, fresh }),
  helperSay: (session, id, text) => invoke("helper_say", { session, id, text }),
  workStop: (session, which) => invoke("work_stop", { session, which }),
  jobOutput: (session, id) => invoke("job_output", { session, id }),
  askPlan: (source) => invoke("ask_plan", { source }),
  askSend: (source, agent, target, text) => invoke("ask_send", { source, agent, target, text }),
  handOver: (source, agent, next) => invoke("hand_over", { source, agent, next }),
  renameSession: (name, to) => invoke("rename_session", { name, to }),
  stopSession: (name) => invoke("stop_session", { name }),
  restartSession: (name, plan = false) => invoke("restart_session", { name, plan }),
  restoreSessions: () => invoke("restore_sessions"),
  letGo: () => invoke("let_go"),
  removeSession: (name) => invoke("remove_session", { name }),
  skills: () => invoke("skills_list"),
  setSkill: (name, on) => invoke("set_skill", { name, on }),
  setPlugin: (id, on) => invoke("set_plugin", { id, on }),
  past: () => invoke("past"),
  openTerminal: (name) => invoke("open_terminal", { name }),
  made: () => invoke("made"),
  talks: (have) => invoke("talks", { have }),
  groupSay: (names, text, stop) => invoke("group_say", { names, text, stop }),
  browse: (folder) => invoke("browse", { folder }),
  makeFolder: (path) => invoke("make_folder", { path }),
  suggestName: (folder) => invoke("suggest_name", { folder }),
  startSession: (name, folder, agent, resume, latest) => invoke("start_session", { name, folder, agent, resume, latest }),
  limits: () => invoke("limits"),
  onLimits: (f) => on("limits", f),
  setup: () => invoke("setup"),
  setHooks: (on) => invoke("set_hooks", { on }),
  voiceStart: (words, language) => invoke("voice_start", { words, language }),
  voiceStop: (keep) => invoke("voice_stop", { keep }),
  onTalk: (f) => on("talk", f),
  onVoiceLevel: (f) => on("voice-level", f),
  onVoiceWarming: (f) => on("voice-warming", () => f()),
  onVoiceWords: (f) => on("voice-words", f),
  onVoiceTrouble: (f) => on("voice-trouble", f),
  onMaximized: (f) => on("maximized", f),
  onBar: (f) => on("bar", f),
  onSessions: (f) => on("sessions", f),
  onChat: (f) => on("chat", f),
  onQuestion: (f) => on("question", f),
  onMenu: (f) => on("menu", f),
  onMode: (f) => on("mode", f),
  setMode: (name, to) => invoke("set_mode", { name, to }),
  onDraft: (f) => on("draft", f),
  onBack: (f) => on("back", f, true),
  menuChoose: (name, question, index, once) => invoke("menu_choose", { name, question, index, once }),
  menuKey: (name, key, hint) => invoke("menu_key", { name, key, hint }),
  menuClose: (name) => invoke("menu_close", { name }),
  remote: (what) => invoke("remote_ctl", { what }),
  remoteFiles: (dir) => invoke("remote_files", { dir }),
  glance: () => invoke("remote_glance"),
  update: (get) => invoke("update", { get }),
  reopen: () => invoke("reopen"),
};
const wire: Wire = {
  join: (invite) => invoke("remote_join", { invite }),
  ask: (ask) => invoke("remote_ask", { ask }),
  leave: () => invoke("remote_leave"),
  page: (name, port) => invoke("remote_page", { name, port }),
  save: (name, data) => invoke("remote_save", { name, data }),
  lend: (what) => invoke("remote_lend", { what }),
  onLend: (f) => on("remote-lend", f),
  onLine: (f) => on("remote-line", f),
  onTell: (f) => on("remote-tell", f),
};

/** In a plain browser (design work, screenshots, tests): fake sessions. */
const own = "__TAURI_INTERNALS__" in window ? { bridge: tauri, wire } : await import("./fake").then((f) => ({ bridge: location.search.includes("late") ? late(f.fake) : f.fake, wire: f.fakeWire }));
/** ?late: every answer comes after 0 to 700 ms, so not in the order of the questions. */
function late(b: Bridge): Bridge {
  let n = Number(new URLSearchParams(location.search).get("late")) || 1;
  const some = () => (n = (n * 48271) % 2147483647) % 700;
  return Object.fromEntries(Object.entries(b).map(([k, f]) => [k, typeof f !== "function" || /^on[A-Z]/.test(k) ? f : (...a: unknown[]) => {
    const r = (f as (...a: unknown[]) => unknown)(...a);
    return r instanceof Promise ? r.then((v) => new Promise((go) => setTimeout(() => go(v), some())), (e) => new Promise((_, no) => setTimeout(() => no(e), some()))) : r;
  }])) as unknown as Bridge;
}
export const line: Wire = own.wire;
export const bridge: Bridge = isGuest() ? overTheLine(own.bridge, own.wire) : own.bridge;
