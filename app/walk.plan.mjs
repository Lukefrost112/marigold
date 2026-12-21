// What people come to Marigold for, walked by ~/.claude/skills/ux-that-works/scripts/walk.mjs:
//   npx vite build && npm run preview -- --port 4196      then, in another terminal:
//   node ~/.claude/skills/ux-that-works/scripts/walk.mjs walk.plan.mjs /tmp/walk
const row = (n) => (p) => p.locator(`nav button.row[aria-label^="${n} ("]`);
const button = (name, o = {}) => (p) => p.getByRole("button", { name, ...o });
const seen = (text) => (p) => p.getByText(text).first().isVisible();
const box = (p) => p.getByRole("textbox", { name: /^Message/ });
const called = (what) => (p) => p.evaluate((w) => window.calls.some((c) => c.startsWith(w)), what);
const beam = async (p) => { await row("footbridge")(p).click(); await p.getByText("Found it.").waitFor(); await p.waitForTimeout(400); };

export default {
  base: process.env.BASE ?? "http://127.0.0.1:4196/",
  viewport: { width: 1180, height: 780 },
  ready: beam,
  tasks: {
    "what-is-running": { need: "Is anything still running in this session, and how much of it is done?", url: "?busy", best: 0, steps: [], done: async (p) => (await seen("33 of 48")(p)) && (await p.getByText(/3 (background )?commands/).first().isVisible()), tabs: box },
    "who-needs-me": { need: "Which of my sessions is waiting for me? Answer it.", best: 2, steps: [["the yellow session", "click", row("shopfront")], ["yes", "click", (p) => p.getByRole("button", { name: /^(1 )?Yes\b/ }).first()]], done: called("answer") },
    "who-needs-me-keys": { need: "The same, without the mouse", best: 2, steps: [["to the one that waits", "key", "Control+1"], ["yes", "key", "1"]], done: called("answer") },
    "say-something": { need: "Tell Claude one more thing while it works", best: 2, steps: [["write", "type", "Use the hand sum for this one"], ["send", "key", "Enter"]], done: seen("Use the hand sum for this one") },
    "stop-it": { need: "Stop, this is going the wrong way", best: 1, steps: [["the stop button", "click", button(/^Stop/)]], done: called("interrupt") },
    "look-into-a-subagent": { need: "What is this subagent doing?", url: "?busy", best: 1, steps: [["its line under the session", "click", (p) => p.locator("nav .subs").getByRole("button", { name: /Check the plot code/ })]], done: (p) => p.getByRole("dialog").isVisible() },
    "write-to-a-subagent": { need: "Tell that subagent something", url: "?busy", best: 3, steps: [["its line under the session", "click", (p) => p.locator("nav .subs").getByRole("button", { name: /Check the plot code/ })], ["write", "type", "Also look at the legend"], ["send", "key", "Enter"]], done: (p) => p.getByRole("dialog").getByText("Also look at the legend").isVisible() },
    "stop-a-command": { need: "Stop the site it left running, nothing else", url: "?busy", best: 2, steps: [["the line that says what runs", "click", button(/background command/)], ["the command", "click", (p) => p.getByRole("button", { name: /Start the site for a look/ }).last()], ["stop it", "click", (p) => p.getByRole("dialog").getByRole("button", { name: /^Stop/ })]], done: called("end") },
    "another-session": { need: "Go to my notes and back", best: 2, steps: [["notes", "click", row("notes")], ["back", "click", row("footbridge")]], done: seen("Found it.") },
    "what-changed": { need: "Which files did it change, and how?", best: 1, steps: [["Files", "click", button(/^Files/)]], done: (p) => p.getByRole("region", { name: "Beside the chat" }).isVisible() },
    "new-session": { need: "Start Claude in a folder I used before", best: 2, steps: [["the plus", "click", button(/^New session/)], ["start", "click", (p) => p.getByRole("dialog").getByRole("button", { name: /^Start/ })]], done: called("start") },
    "old-conversation": { need: "Find the conversation about the bridge from last week", best: 3, steps: [["search", "key", "Control+Shift+R"], ["a word of it", "type", "bridge"]], done: async (p) => (await p.getByRole("dialog").getByRole("listitem").count()) > 0 },
    "change-the-model": { need: "Use another model from here on", best: 3, steps: [["the name of the model", "click", button(/Change the model/)], ["another one", "click", button(/Fable/)]], done: called("choose"), ready: async (p) => { await row("notes")(p).click(); await button(/Change the model/)(p).waitFor(); await p.waitForTimeout(400); } },
    "talk": { need: "Say it instead of typing it", best: 1, steps: [["hold Space and talk", "hold", " "]], done: async (p) => (await box(p).inputValue()).trim().length > 3 },
    "talk-by-mouse": { need: "The same, without knowing the key", best: 2, steps: [["the microphone", "click", button(/^(Talk|Dictate|Speak)/)], ["and again", "click", button(/^Stop listening/)]], done: async (p) => (await box(p).inputValue()).trim().length > 3 },
    "find-a-command": { need: "I know there is something to rename this", best: 3, steps: [["search everything", "key", "Control+k"], ["a word", "type", "rename"], ["take it", "key", "Enter"]], done: (p) => p.getByRole("dialog").isVisible() },
    "stop-by-its-other-name": { need: "There must be a way to end this session", best: 3, steps: [["search everything", "key", "Control+k"], ["my word for it", "type", "kill"], ["take it", "key", "Enter"]], done: (p) => p.getByRole("dialog", { name: /Stop footbridge/ }).isVisible() },
    "start-where-one-runs": { need: "Start one more in the folder of this one", best: 3, steps: [["new", "key", "Control+Shift+N"], ["the folder", "click", (p) => p.getByRole("dialog").getByRole("option", { name: /^footbridge/ })]], done: (p) => p.getByRole("dialog").getByText(/open in this folder already/).isVisible() },
    "get-out": { need: "I opened the wrong thing", url: "?busy", best: 2, steps: [["settings", "key", "Control+,"], ["out again", "key", "Escape"], ["and write", "type", "still here"]], done: async (p) => (await box(p).inputValue()).includes("still here") },
  },
};
