import { needs } from "./logic";
import type { Row, Sessions } from "./types";

export type Sound = "sent" | "finished" | "needs" | "stopped";

/** Settings > Sounds, as settings.tsx keeps it; read here so that what sends needn't know the settings. */
const on = () => {
  try {
    return (JSON.parse(localStorage.getItem("marigold-prefs") ?? "{}") as { sounds?: boolean }).sounds !== false;
  } catch {
    return true;
  }
};

let audio: AudioContext | undefined;
const loaded = new Map<Sound, Promise<AudioBuffer>>();
/** Without a sound card, or before the first click in the window, there is none; nothing waits for it. */
export async function play(sound: Sound): Promise<void> {
  if (typeof AudioContext === "undefined" || !on()) return;
  try {
    const a = (audio ??= new AudioContext());
    if (!loaded.has(sound)) loaded.set(sound, fetch(`/sounds/${sound}.wav`).then((r) => r.arrayBuffer()).then((b) => a.decodeAudioData(b)));
    const buffer = await loaded.get(sound)!;
    if (a.state !== "running") await Promise.race([a.resume(), new Promise((_, no) => setTimeout(no, 300))]);
    const s = a.createBufferSource();
    s.buffer = buffer;
    s.connect(a.destination);
    s.start();
    ((window as unknown as { heard?: string[] }).heard ??= []).push(sound);
  } catch {
    loaded.delete(sound);
  }
}

/** What is new in one session: it asks, an error ended its turn, or it has answered. One you stopped yourself has no answer. */
export function change(was: Row | undefined, r: Row): Exclude<Sound, "sent"> | null {
  if (!was) return null;
  // Two one after the other, and the list saw no moment between them: the second is news too. By its time, not its words: those can change.
  const next = was.status === "waiting" && r.status === "waiting" && was.since_ms !== null && r.since_ms !== null && was.since_ms !== r.since_ms;
  if (needs(r)) return needs(was) && !next ? null : "needs";
  if (r.status !== "idle") return null;
  if (r.failed) return was.failed ? null : "stopped";
  return was.status === "working" && r.note ? "finished" : null;
}

/** Follows the list. What is new must last a second and a half (between two steps a session can look finished for a moment), several
 *  at once are one sound, the most important, and what finishes in front of you needs none. */
export type News = Exclude<Sound, "sent">;
export function follow(sound: (s: Sound) => void, looking: (name: string) => boolean, each: (r: Row, s: News) => void = () => {}): (data: Sessions | null) => void {
  let rows = new Map<string, Row>();
  const news = new Map<string, Exclude<Sound, "sent">>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const tell = () => {
    timer = undefined;
    const now = [...news].filter(([name, s]) => {
      const r = rows.get(name);
      return r && (s === "needs" ? needs(r) : r.status === "idle" && !(s === "finished" && looking(name)));
    });
    for (const [name, s] of now) each(rows.get(name)!, s);
    const all = now.map(([, s]) => s);
    news.clear();
    const first = (["needs", "stopped", "finished"] as const).find((s) => all.includes(s));
    if (first) sound(first);
  };
  return (data) => {
    if (!data || data.error) return;
    for (const r of data.rows) {
      const c = change(rows.get(r.name), r);
      if (c) news.set(r.name, c);
    }
    rows = new Map(data.rows.map((r) => [r.name, r]));
    if (news.size && !timer) timer = setTimeout(tell, 1500);
  };
}
