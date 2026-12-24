import { expect, test } from "vitest";
import bridge from "./bridge.ts?raw";
import remote from "./remote.ts?raw";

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
