/** What the Rust side sends (src-tauri/src/main.rs, host/src/files.rs, marigold_core::chat, marigold_core::transcript). */
/** An agent that Marigold can start, in the order they are offered. */
export const AIS = ["claude", "gemini", "chatgpt"] as const;
export type Ai = (typeof AIS)[number];
export type Agent = Ai | "other";
export type Status = "idle" | "working" | "waiting" | "exited";

export interface Row {
  name: string;
  cwd: string;
  agent: Agent;
  status: Status;
  /** At its prompt because of an error, which `note` names. */
  failed?: boolean;
  /** Its answer ended with a question, which is its `note`: it waits for you, with no menu open. */
  asks?: boolean;
  activity: string;
  note: string;
  /** What it is doing, in its own few words (`marigold doing`). */
  doing?: string | null;
  tool: string | null;
  since_ms: number | null;
  agents: number;
  /** What runs under it, or did a moment ago. */
  work: Work;
  /** How it is arranged (crates/core/src/prefs.rs); a page without the program behind it may leave these out. */
  color?: Tag | null;
  icon?: string | null;
  pinned?: boolean;
  project?: string | null;
}
export const TAGS = ["slate", "red", "orange", "amber", "green", "teal", "blue", "violet"] as const;
export type Tag = (typeof TAGS)[number];
/** Sessions in its folder belong to it by themselves. */
export interface Project { name: string; folder?: string | null }
/** One change to how the sessions are arranged. `project` "": in none. */
export type Change =
  | { do: "place"; name: string; before: string | null; after: string | null; pinned: boolean | null; project: string | null }
  | { do: "pin"; name: string; on: boolean }
  | { do: "color"; name: string; color: Tag | null }
  | { do: "icon"; name: string; icon: string | null }
  | { do: "project"; name: string; project: string }
  | { do: "new_project"; project: string; folder: string | null; name: string | null }
  | { do: "edit_project"; project: string; to: string; folder: string | null }
  | { do: "remove_project"; project: string }
  | { do: "move_project"; project: string; by: 1 | -1 };
/** What runs under a session (host/src/work.rs): running, and what ended in the last ten minutes. Times in ms. */
export interface Helper { id: string | null; desc: string; kind: string; activity: string; started: number; ended: number | null }
/** One part of a workflow. `title` "": its agents name none. */
export interface Phase { title: string; state: "done" | "now" | "next"; helpers: Helper[] }
export interface Flow { id: string; name: string; summary: string; started: number; ended: number | null; outcome: string | null; phases: Phase[] }
/** A command left running in the background. `by`: the subagent that started it. */
export interface Job { id: string; what: string; command: string; started: number; ended: number | null; by: string | null }
export interface Work { helpers: Helper[]; flows: Flow[]; jobs: Job[] }
export interface Which { what: "helper" | "flow" | "job"; id: string }
/** What a command printed. `cut`: only its end. */
export interface Printed { text: string; cut: boolean }
/** A subagent's conversation for its panel. */
export interface AgentChat { update: { from: number; items: Item[]; earlier: boolean } | null; missing: boolean; running: boolean; /** It takes messages. */ can_say: boolean; desc: string; activity: string; started: number }
/** `can_type`: the running keeper takes messages from this window. */
/** What ran before the last restart and can be opened again. */
export interface Before { name: string; cwd: string }
/** A heavy job in the queue all sessions share (core/src/heavy.rs). `session` null: started outside of them. */
export interface Heavy { pid: number; session: string | null; what: string; command: string; mb: number; since_ms: number; waits: boolean }
export interface Sessions { rows: Row[]; projects?: Project[]; left?: Before[]; heavy?: Heavy[]; error: string | null; can_type: boolean }

export interface Text { text: string; cut: boolean }
export interface ToolItem {
  kind: "tool";
  id: string;
  name: string;
  summary: string;
  detail: Text;
  files: string[];
  /** How many lines came and went, counted in the file and not in `detail`. */
  lines?: [add: number, del: number] | null;
  made: { title: string; url: string | null } | null;
  result: { text: Text; error: boolean; images: number } | null;
}
export type Item =
  /** `going`: only here, for one that was sent and that Claude has not written down yet. */
  | { kind: "you"; text: string; cut: boolean; from: string | null; pics?: string[]; going?: boolean }
  | ({ kind: "reply" } & Text)
  | ToolItem
  /** `model`: another one answers from here on; `lowered` when Claude Code did that by itself. */
  | { kind: "note"; text: string; model?: { from: string; to: string; lowered: boolean } }
  /** Claude asked its advisor. `text`: what it said, if Claude Code wrote it down in the clear (mostly it doesn't). */
  | { kind: "advice"; model: string | null; since_ms: number; until_ms: number | null; failed: boolean; text: Text | null }
  /** "/context" or "! ls", and what it said. `going`: only here, for one that is on its way. */
  | { kind: "command"; input: string; output: string | null; cut: boolean; going?: "choose" | "nothing" | "stopped" | "closed" | "chosen" };

export type Stamp = [reading: number, updates: number];
export interface ChatEvent {
  session: string;
  generation: number;
  /** The first since you turned to it: how it is, not news. */
  first?: boolean;
  /** What there is of this chat once this is taken. Given back to `select`, only what is new since then comes. */
  stamp?: Stamp;
  missing: boolean;
  /** `queue`: sent while Claude works, and not read by it yet. `wordless`: how many more there are that Claude Code doesn't give the words of. */
  update: { from: number; items: Item[]; earlier: boolean; queue?: string[]; wordless?: number; /** Written in this turn so far. */ tokens?: number; /** Who answered last ("claude-opus-5-5"). */ model?: string | null } | null;
}
export interface Choice { key: string; label: string; detail: string }
export interface Question { text: string; choices: Choice[]; pointer: number; anchor: string; /** Nothing to choose: an answer in your own words. */ write?: boolean }
/** A menu that a command opened over Claude's prompt: its text, the keys it takes, and its choices if it has numbers. */
export interface OpenMenu { text: string; hint: string; question: Question | null }
export interface MenuEvent { session: string; menu: OpenMenu | null }
export interface QuestionEvent { session: string; question: Question | null }

export type FileKind = "page" | "markdown" | "image" | "pdf" | "text" | "other";
export interface Shown {
  path: string;
  name: string;
  kind: FileKind;
  text: string | null;
  cut: boolean;
  /** Under the artifact origin, when it can be drawn as it is. */
  served: string | null;
  stamp: string;
}
/** Something from the conversation that can be shown beside it. */
export interface Output { path: string; title: string; url: string | null; made: boolean }
/** One of those, from any session (crates/core/src/made.rs). `title`: empty when only its file's name says it. */
export interface Found extends Output { session: string; at: number }

/** One message from a session to another (crates/core/src/talks.rs). `cut`: only its beginning was kept. */
export interface Talk { at: number; from: string; to: string; text: string; cut: boolean; state: "arrived" | "waits" | "too_late" | "gone" | "too_many" | "lost"; /** You wrote it in the group chat: `from` and `to` are empty then. */ you?: { to: Got[]; stop: boolean } }
/** What became of it for one session (crates/core/src/group.rs). */
export interface Got { name: string; how: "told" | "stopped" | "silent" | "asks" | "rests" | "lost"; why?: string }

/** What an agent may do without asking (crates/core/src/mode.rs). */
export type Mode = "manual" | "edits" | "plan" | "auto" | "bypass" | "dontask" | "default";
/** The mode it is in now; `found` false: the session doesn't have the one that was asked for. */
export interface Turned { mode: Mode; found: boolean }

/** The sidebar's foot (host/src/desk.rs). */
export interface Claude { percent: number; resets: string | null; day: number | null; line: number | null; over: boolean; mine: number | null; others: number | null; level: "calm" | "warn" | "high" }
export interface LimitWindow { percent: number; resets: string | null }
/** What is missing first, on this machine. */
export interface Setup { state: "ready" | "no-wsl" | "no-linux" | "no-helper" | "no-agent" | "no-sign-in"; distro: string; hooks: boolean; claude: boolean; gemini: boolean; chatgpt?: boolean; /** Somebody has signed in to Codex. */ chatgpt_signed_in?: boolean; /** Codex has the hooks, and waits for a yes before it runs them. */ chatgpt_asks?: boolean; voice: boolean }

export interface Update { own: string; ready: string | null }
export interface Plan { five_hour: LimitWindow | null; week: LimitWindow | null; level: "calm" | "warn" | "high" }
export interface Limits { claude: Claude | null; gemini: Plan | null; chatgpt?: Plan | null }
/** The folders in one folder; `more` aren't shown. */
export interface Listing { path: string; folders: string[]; more: number }
export interface Folders { recent: string[] }
export interface Past { id: string; title: string; project: string; cwd: string; ago: string; prompts: number | null; open_as: string | null; agent: Ai }

/** The Skills page (host/src/skills.rs). */
export interface Skill { name: string; description: string; on: boolean; switch: boolean }
export interface SkillGroup { kind: "yours" | "plugin" | "synced" | "gemini" | "chatgpt"; title: string; plugin: string | null; on: boolean; skills: Skill[] }
export interface Skills { groups: SkillGroup[]; problem: string | null }

/** Ask the other agent: what the dialog starts with. `target` null: a new session (`new_name`) in `cwd`. */
export interface AskPlan { source: string; /** The one picked to start with. */ agent: string; choices: { agent: string; targets: { name: string; status: string }[] }[]; cwd: string; text: string; new_name: string; max_chars: number }
