// The window at the top: answer the question and the marigold goes away, until another session needs you.
const $ = (s) => document.querySelector(s);
const ICON = {
  waiting: '<svg width="20" height="20" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10"/><path d="M10 9a2 2 0 1 1 2.9 1.8c-.6.3-.9.8-.9 1.4v.8"/><path d="M12 16.5v.01"/></svg>',
  done: '<svg width="20" height="20" viewBox="0 0 24 24" aria-hidden="true"><path d="m5 14 3.5 3.5L19 6.5"/></svg>',
  working: '<span class="dots"><i></i><i></i><i></i></span>',
};
const SAYS = { waiting: "Needs you", working: "Working", done: "Done" };
const sessions = [
  { name: "Publish the recipe site", s: "waiting", note: "Wants to push a branch", time: "45s", you: "The site is ready. Put it online.",
    text: "The build is clean and every link works. To publish it, I need to push the launch branch.", ask: "Push the launch branch?", command: "git push origin launch",
    choices: ["Yes", "Yes, and don’t ask again for git push", "No, do something else"], after: "Publishing the site" },
  { name: "Fix the deflection plot", s: "working", note: "Running the tests", time: "23s", you: "The plot is wrong near the support. Can you find out why?",
    text: "Found it. The solver counts the fixed point as free, so the support moves a little when it should not move at all. I’m running the tests now.",
    ask: "Delete the old plot?", command: "rm plots/old-deflection.svg", choices: ["Yes", "No, keep it"], after: "Drawing the new plot" },
  { name: "Weather bot alerts", s: "done", note: "All 12 tests pass", time: "2m", you: "Only message me when it will rain in the next two hours.",
    text: "Done. It checks every ten minutes and stays quiet unless rain is likely. All 12 tests pass.",
    ask: "Start it when the computer starts?", command: "systemctl --user enable weather-bot", choices: ["Yes", "No, I’ll start it myself"], after: "Setting it up" },
];
let open = 0;
let turn = 0;
let next;

function draw(focus) {
  $("#rows").replaceChildren(...sessions.map((x, i) => {
    const li = document.createElement("li");
    const b = document.createElement("button");
    Object.assign(b, { className: "row", type: "button", onclick: () => ((open = i), draw("row")) });
    b.dataset.s = x.s;
    if (i === open) b.setAttribute("aria-current", "true");
    b.innerHTML = `<span class="state" role="img" aria-label="${SAYS[x.s]}">${ICON[x.s]}</span><span class="face only-bad" aria-hidden="true"></span><span class="words"><span class="name"></span><small><span class="note"></span><time></time></small></span><span class="pill only-bad" aria-hidden="true">● Active</span>`;
    b.querySelector(".name").textContent = x.name;
    b.querySelector(".note").textContent = x.note;
    b.querySelector("time").textContent = x.time;
    b.querySelector(".face").textContent = x.name.split(" ").map((w) => w[0]).join("").slice(0, 2).toUpperCase();
    li.append(b);
    return li;
  }));
  const x = sessions[open];
  $("#name").textContent = x.name;
  $("#you").textContent = x.you;
  $("#text").textContent = x.text;
  $("#said").hidden = !x.said;
  $("#said").textContent = x.said ?? "";
  const ask = $("#ask");
  ask.hidden = x.s !== "waiting";
  $("#hint").textContent = x.s === "waiting" ? "Answer the question first" : x.s === "working" ? "Add something while it works" : "Write to Claude";
  if (x.s === "waiting") {
    $("#title").textContent = x.ask;
    $("#command").textContent = x.command;
    $("#choices").replaceChildren(...x.choices.map((c, i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.onclick = () => answer(i);
      const k = document.createElement("kbd");
      k.textContent = i + 1;
      b.append(k, c);
      return b;
    }));
  }
  if (focus === "row") $("#rows").children[open].firstChild.focus({ preventScroll: true });
}

function answer(i) {
  const x = sessions[open];
  if (x.s !== "waiting") return;
  const yes = x.choices[i].startsWith("Yes");
  Object.assign(x, { s: yes ? "working" : "done", note: yes ? x.after : "Waits for your next word", time: "1s", said: `You answered: ${x.choices[i]}` });
  $("#live").textContent = "Answered. Nothing needs you now.";
  draw("row");
  clearTimeout(next);
  next = setTimeout(another, 4500);
}

/** Someone always needs you sooner or later. */
function another() {
  turn = (turn + 1) % sessions.length;
  const x = sessions[turn];
  Object.assign(x, { s: "waiting", note: "Has a question", time: "1s", said: undefined });
  // Only the list and, if it is open, its chat: never take the reader to another session.
  const had = document.activeElement?.closest("#rows");
  draw(had ? "row" : undefined);
  $("#live").textContent = `${x.name} needs you.`;
  if (turn === open) $("#ask").classList.add("enter");
}

// 1, 2, 3 answer, as in the app: only while the window is what you are using.
$("#app").addEventListener("keydown", (e) => {
  const i = "123".indexOf(e.key);
  if (i < 0 || e.ctrlKey || e.altKey || e.metaKey || i >= (sessions[open].choices?.length ?? 0)) return;
  if (sessions[open].s === "waiting") (e.preventDefault(), answer(i));
});
for (const b of document.querySelectorAll(".seg button")) {
  b.onclick = () => {
    const bad = b.dataset.look === "bad";
    $("#app").classList.toggle("bad", bad);
    for (const o of document.querySelectorAll(".seg button")) o.setAttribute("aria-pressed", o === b);
    $("#why").textContent = bad ? "Same words, same data. Which session needs you?" : "Answer the question, with a click or with 1, 2, 3.";
  };
}
draw();
