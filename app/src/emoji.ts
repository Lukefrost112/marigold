import { useEffect, useState } from "react";
import type { Cmd } from "./commands";

/** An emoji, its short names, and words it is found by (data/README.md). */
export type Emoji = [sign: string, names: string, words: string];
let all: Emoji[] | undefined;
/** Read when the first ":" is typed: it is a long list. */
export function useEmoji(wanted: boolean): Emoji[] {
  const [list, set] = useState(all);
  useEffect(() => {
    if (wanted && !all) void import("./data/emoji.json").then((m) => set((all = m.default as Emoji[])));
  }, [wanted]);
  return list ?? all ?? [];
}

/** The ":smi" that ends at the cursor. Not in 10:30, https: or a::b; and with two letters at least, as ": " and ":)" are common. */
export function emojiAt(text: string, cursor: number): { start: number; query: string } | null {
  const m = /(?:^|[\s(])(:([\p{L}\p{N}_+-]{2,30}))$/u.exec(text.slice(0, cursor));
  return m && { start: cursor - m[1]!.length, query: m[2]!.toLowerCase() };
}

/** The ones it can be, best first: its name begins so, a word of its name does, or a word it is found by. */
export function findEmoji(list: Emoji[], query: string, most = 8): Cmd[] {
  const found: { rank: number; e: Emoji; name: string }[] = [];
  for (const e of list) {
    const names = e[1].split(" ");
    const exact = names.find((n) => n === query), first = exact ?? names.find((n) => n.startsWith(query)), part = first ?? names.find((n) => n.split("_").some((w) => w.startsWith(query)));
    const rank = exact ? 0 : first ? 1 : part ? 2 : e[2].split(" ").some((w) => w.startsWith(query)) ? 3 : 4;
    if (rank < 4) found.push({ rank, e, name: part ?? names[0]! });
  }
  return found.sort((a, b) => a.rank - b.rank || a.name.length - b.name.length).slice(0, most).map(({ e, name }) => ({ sign: e[0], name: `:${name}:`, takes: "", what: "", skill: false }));
}

/** ":joy:" written out, with its last colon just typed. */
export function written(list: Emoji[], text: string, cursor: number): { text: string; cursor: number } | null {
  const m = /(?:^|[\s(])(:([\p{L}\p{N}_+-]{2,30}):)$/u.exec(text.slice(0, cursor)), e = m && list.find((e) => e[1].split(" ").includes(m[2]!.toLowerCase()));
  if (!m || !e) return null;
  const start = cursor - m[1]!.length;
  return { text: text.slice(0, start) + e[0] + text.slice(cursor), cursor: start + e[0].length };
}
