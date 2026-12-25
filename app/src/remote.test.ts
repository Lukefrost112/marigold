import { expect, test } from "vitest";
import bridge from "./bridge.ts?raw";
import remote from "./remote.ts?raw";
import { overTheLine, type Line, type Wire } from "./remote";

/** Everything the window can ask its program for, and what becomes of it when the sessions are somebody else's. One that is in no
 *  list fails here: so nothing new reaches a guest's own computer, or the owner's, without a decision. */
const names = (text: string) => [...text.matchAll(/^ {2}([a-zA-Z]+)\(/gm)].map((m) => m[1]!);
/** The window, the microphone and the settings of the computer one sits at. */
const OWN = ["window", "onMaximized", "openLink", "hideBar", "onBar", "voiceStart", "voiceStop", "onTalk", "onVoiceLevel", "onVoiceWarming", "onVoiceWords", "onVoiceTrouble", "setup", "remote", "remoteFiles", "glance", "update", "reopen"];

test("every command has a rule for a guest", () => {
  const all = names(bridge.split("export interface Bridge {")[1]!.split("\n}")[0]!);
  expect(all.length).toBeGreaterThan(50);
  const over = remote.split("...own,")[1]!.split("\n}")[0]!;
  const ruled = new Set([...over.matchAll(/(?:^|[\s,{])([a-zA-Z]+):/g)].map((m) => m[1]!));
  expect(all.filter((n) => !ruled.has(n) && !OWN.includes(n))).toEqual([]);
});

test("what was on its way when the line broke comes to an end, and the next one goes", async () => {
  let say: (l: Line) => void = () => {}, tell: (t: never) => void = () => {};
  const asked: { do?: { id: number } }[] = [];
  const wire = { ask: async (a: object) => void asked.push(a), onLine: (f: typeof say) => ((say = f), () => {}), onTell: (f: typeof tell) => ((tell = f), () => {}) } as unknown as Wire;
  const b = overTheLine({} as never, wire);
  say({ line: "on" });
  const first = b.send("notes", "are you there?").then(() => "sent", String);
  await Promise.resolve();
  say({ line: "off", refused: false });
  expect(await Promise.race([first, new Promise((r) => setTimeout(r, 200, "still waiting"))])).toMatch(/connection broke/);
  say({ line: "calling" });
  say({ line: "on" });
  const next = b.send("notes", "again");
  tell({ done: { id: asked.at(-1)!.do!.id, ok: null, error: null } } as never);
  expect(await next).toBeNull();
});
