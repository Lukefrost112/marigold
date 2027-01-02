# Marigold: how it looks and why

Six looks were built with the same data and two people picked this one, "Soft", on 20 Dec 2026. The general rules are in two skills:
[not-vibe-coded](https://github.com/Lukefrost112/not-vibe-coded) (looks) and [ux-that-works](https://github.com/Lukefrost112/ux-that-works)
(behaviour). Read this before changing a screen; a new rule goes here first.

- **Job:** keep several Claude sessions going at once. The first thing to see is which one needs you.
- **Layout:** rounded panes on a darker ground. Sessions on the left, the chat in the middle, and on the right one thing
  beside it: the files, or a terminal. Nothing you use together with the chat covers it, unless the window is too small.
  The sidebar is 264 px, and 300 from a 1280 px window on; folded it is 64.
- **What opens by itself:** something Claude made, while you watch. Never in place of a terminal or of code you are reading.
- **Genre:** a quiet tool. The frame steps back, the conversation stands out.
- **Colour, 60 / 30 / 10:** ground, panes, marigold. **Marigold means "this needs you" or "do this"**: the waiting session,
  the question, Send, Yes. Never for decoration, code or links.
- **Dark is the main theme.** It follows Windows. Depth comes from lighter surfaces: pane against ground 1.33, tile against
  pane 1.36. That step is as clear as in light (1.36). A waiting row is a dark tint with light text.
- **Type:** Figtree, 13 (details, code), 16 (everything else), 22 (the one heading). Weights 400 and 600. Code and terminal:
  JetBrains Mono. Arabic has its own font, see below.
- **Icons:** Hugeicons, stroke 1.8. Only where an icon is faster than the word.
- **The one standout moment:** Claude's question, in the place where you write, in marigold. Its answers are rows of one
  width with one left edge, all of them clearly buttons, and always in view: what it is about
  gets shorter first, and in a window under 560 px high the message box makes room. `page.check.mjs` holds this down to
  520 x 420, the smallest window.
  The scanner calls this card nested (`nested-cards` on `.dock`): a card inside the chat pane. Kept on purpose, it is the
  one thing that must stand out. Nothing else may be a card inside a card.
- **The command box in it** is for running the command yourself: it holds the command alone, its description
  stands above. "Copy" is there only when the chat has the very same command; the terminal's lines are broken and mixed
  with other words, so those are never copied.
- **What you open stays where it is**, also at the end of a chat: the page follows new text, never what you unfolded. And up is up from the first
  pixel: a gentle finger must get away from an answer that is still being written.
- **A state is told as it is:** a turn that ended by an error is a red triangle and says why, never the tick. After four minutes without
  a step (ten in one tool) the dots stand still: "No new step for a while". Never "stuck": nobody knows that.
- **Motion:** what moves has a job: see "Motion" below.
- **Parts:** Radix (menus, tooltips) for behaviour, cmdk (Ctrl+K), react-resizable-panels, xterm.js. The sample used HeroUI;
  the app has the look without it, because its own tested parts already do that work.

## Motion

The first set got this answer: "the animations are smooth but they feel wrong or snappy or out of place or useless … make them blend
with each other". Each one was fine alone. Together there were nine durations, five curves and three entrances, so nothing belonged to
anything else. Now there is one way of moving, and few things that do. The chapter behind it: `motion.md` in the skill `not-vibe-coded`;
the parts: `src/motion.tsx`; the rest: the motion block at the end of `styles.css`.

**One curve, three sizes.** A spring that comes to rest without swinging past (`--spring`, in JS `SPRING`). It has covered 90% of the way
after about 45% of its time: that is what the hand feels, not the full number.

| Size | Time | For |
|---|---|---|
| hover | 100 ms | a colour under the pointer |
| `--s` | 180 ms | small: pressed, menus, the "Latest" button, an icon that turns into another |
| `--m` | 280 ms | something in the page: a message, a row that moves, a list that opens in place |
| `--l` | 380 ms | a whole surface: the drawer, the chat making room for Files |

A fade takes two thirds of its size's time, leaving takes three fifths. No other number is allowed; `film.mjs` lists the ones it finds.

| What | How | Why |
|---|---|---|
| Buttons | give way to 96% while pressed | they heard you |
| A row that moves, by you or because it needs you | glides there, the others make room. Interrupted, it goes on from where it is at the speed it has | you see where it went |
| What opens in place (steps, the running line, the queue, a question, an error) | its room opens, its content fades in (`Opens`) | nothing under it jumps |
| Files, a page or the overview comes or goes | the chat slides over (`useMovesOver`) | the same text in a new place |
| A new message at the end | the page goes up, the message fades in | the eye keeps its line |
| Menus and tooltips from a button | grow from it | where they came from |
| A subagent, workflow or command | the drawer slides in from the end side, and back | it lies over the chat |
| Copy, Send and Stop | one turns into the other | |

**Doesn't move:** right-click menus, Ctrl+K, the shortcuts, another session (its messages are there, they don't arrive: `settling`),
old messages, a list one after the other, and anything only because it could. The lap of light round the message box is gone for that reason.

- **What asks for it decides**, not what it is: the same row glides when it was moved and is simply there when you come to it.
- **Closed while it still comes in, it turns round where it is** (24 Dec): the drawer, dialogs and the shade under them are transitions,
  like `.opens` and `.cover`. Radix waits only for a CSS animation before it takes something away, so on their way out they also run
  `stay`, which moves nothing. Menus still have an animation each way: they are too short to be caught half-way. `page.check.mjs`, part `turning`.
- **Back in a session, nothing moves:** you are where you were. What came meanwhile has a line, "New", over it.
- **Focus goes back at once** when something closes. What is closing is `inert`, and that doesn't count as having the focus (`focus.ts`).
- **Windows' "Animation effects" off:** nothing travels, grows or turns; the dots fade.
- **Look at it:** `film.plan.mjs` stops each motion at four moments; `--k: 6` on `<html>` makes everything six times slower.
  `page.check.mjs`, part `motion`, holds down what must not move.

**The caret** (`caret.ts`, 22 Dec) is marigold, the one exception to "yellow is only for what needs you": it is where you are, and it was asked
for. Windows' own can't glide or fade, so a drawn one stands over it: 90 ms to where you move it, never more than 3 px behind what you type, whole while you type, breathing when you
rest, still after a minute. `--caret` is darker than the accent on light, or a line of 2 px isn't seen. With animations off, or while letters are
composed, it is the box's own again.
It must be tested at every text size (23 Dec): the size is a zoom, and at 90% the caret stood a tenth of the line behind the letters, on the one
computer that used it, while every test ran at 100%.

**The list of sessions** (22 Dec) is as wide as you drag its edge (`edge.tsx`): 220 to 520, never more than 45 % of the window, a double click puts it
back. What a session is doing takes two lines before it is cut off.

## Going to another session (21 Dec)

The complaint: "why does it take a sec for the whole chat to load in when i switch sessions". Four things took the time: the reader looked only
every 300 ms, read 3 to 48 MB through `\\wsl.localhost` each time, sent all of it, and the page formatted all of it again.

- **The page keeps the chats you looked at** (12, `kept` in `app.tsx`). Going back shows it in the next picture.
- **It says what it has** (`select(name, stamp)`), so only what was written since then is sent. If something doesn't fit, it asks for all.
- **The host keeps its readings too** (`host/src/chats.rs`), is woken by the click, and reads the other running sessions ahead.
- **A formatted text is kept** (`formatted` in `markdown.tsx`), and a new file in the chat no longer formats every message again.
  The same change took each word that Claude writes from about 125 to 18 ms in a chat of 6,000 pieces.
- First 16 pieces are drawn, then the others when the page has a moment.

## Arabic and right to left

The window speaks English and never turns round. What people and Claude write can be Arabic, anywhere.

- **Text follows itself.** A message, a question, a list, a table or a name stands the way its own first letter reads
  (`dir="auto"`). An Arabic name inside an English sentence is wrapped (`its` in `src/words.ts`).
- **What never turns:** code, commands, terminals, paths, addresses, keys.
- **An Arabic keyboard** has the same shortcuts, and ١٢٣ answer a question like 1 2 3 (`pressed` in `src/logic.ts`).
- **CSS:** `ps-`/`pe-`/`ms-`/`me-`, `inset-inline`, `text-align: start`, not left and right. Arabic gets more line
  height (1.75, headings 1.5) and no letter spacing, because its letters are joined.
- **Font:** IBM Plex Sans Arabic, picked out of three; only its Arabic letters. `src/arabic.css`.

Words: sessions, files, terminal, question. An error says what happened and what to do, and never loses what you typed.
A control that can't work is not drawn: no microphone without Whisper, no choice of agent with only Claude there.

## Talking (the bar)
- The microphone sits left of Send, quiet (dim icon, no fill): Send stays the one marigold button.
- Listening is a shape, not a colour: the microphone becomes five bars that move with your voice, in the text colour,
  and the status line says how to stop. Writing it down shows the dots. An error is red text in the same line, and what
  you typed stays.
- What was said is added to the end of the draft, never sent: you read it before Enter.

## Starting sessions and the limits (22 Dec)

The rules come from `crates/core` (`usage`, `gemini_usage`).

- **New session**: the + beside Sessions, Ctrl+Shift+N, or Ctrl+K. One dialog with two tabs, New and Resume (Ctrl+Shift+R).
  New: agent (Claude or Gemini), folder (pinned ones first, then recent ones, as chips), a name that follows the
  folder until you type one (`footbridge-2` when taken), and "continue the newest conversation here". The agent is the one from last time. A failed start
  says why under the form and keeps everything typed. Resume: search every word; a conversation already running is switched
  to, never started twice.
- **Two or more agents that say their numbers** stand in one small table (Used, week, 5 h, resets), with one thin bar each. One alone keeps its
  bar and says "23% used". The foot never squeezes the list: about 2.5 rows stay, and what is over scrolls.
- **The agent's mark**: with more than one kind of agent in the list, a session that isn't Claude's has a grey mark at the corner of its tile:
  the twins for Gemini, a book for ChatGPT. Not their makers' logos, and no colour: that says whose session it is, and yellow who waits.
- **Lists that scroll fade** at the edge where more is (a `scroll-state` query; a scroll animation never ends, and whoever waits for it hangs).
- **Limits** at the bottom of the sidebar: one bar for each agent that says its numbers, the same for both. Claude's is the week. With a
  daily share set (a number in `~/.config/marigold/pace`), a tick marks today's line and words say under or over it, not colour
  alone. Gemini's is the week too, with its five hours in words under it, while Google's windows haven't ended.
- **Whatever isn't special to one agent works for both, and says that agent's name.** What only Claude Code has (`!`, its
  advisor, workflows, skill switches) isn't offered in a Gemini session.
- Past conversations take ~9 s to read from Windows, so they are read once at start and kept a minute; folders come
  from the conversations too.

## Settings and skills (21 Dec)

Ctrl+, (or the gear at the foot of the sidebar, or Ctrl+K) opens Settings: pages on the left, the page on the right. Everything
applies at once; there is no Save button.

- **General**: theme (like Windows, light, dark), size (90 to 125%, the whole window), what the sidebar shows,
  and the keys. Kept in the window's own storage.
- **Skills**: every skill Claude Code can load, in groups you can jump to (yours, each plugin, from claude.ai), a search over
  name, description and group, and "Only off". Your skills each have a switch (`skillOverrides` in `~/.claude/settings.json`);
  a plugin has one switch for all its skills (`enabledPlugins`); claude.ai skills have none (managed there). A switch moves at
  once and goes back with the reason if writing fails. A settings file that isn't plain JSON turns the switches off and says
  why; it is never rewritten. Each write keeps every other key in its place and leaves `settings.json.before-marigold`.
- Esc in a dialog's search box empties it first; the next Esc closes the dialog (`searchFirst` in ui.tsx).

## The session menu (21 Dec)

Right click a session in the sidebar (or the Menu key on it), or the ⋯ in the chat header: Rename (F2), Restart, and Stop for a
running session or Remove from list for an exited one. The red item sits under a line, last. Stopping or restarting a running
session asks first (it ends what the program is doing); an exited one restarts and is removed at once. Rename keeps what you
typed when the name is taken and says why. Restart continues the session's own conversation (its hook record's id), so two sessions in one folder never swap. The host's actions are tested against a throwaway keeper on its own
socket (`keeper_actions`, ignored by default), never the real one.

## Pictures and files with a message (21 Dec)

Paste a picture into the message box (a screenshot, Win+Shift+S) or drop files on the window: each shows above the text as a
thumbnail (a picture) or an icon (a file) with its own Remove button, and goes with the next message as a path, the text first,
then one path per line. Claude runs in WSL and can't see the Windows clipboard, so a pasted picture is saved as
`~/Pictures/clipboard/paste-<ms>.png` (the host checks the bytes are a picture, at most 30 MB, and writes
a whole file), and a dropped `C:\...` file goes as `/mnt/c/...`. Text with a picture pastes as text. While something is dragged
over the window the box gets an outline and says "Drop to add to the message". A rename takes the pictures along with the text.

## The order of sessions (21 Dec)

**A session keeps its place when it begins and when it finishes** (the complaint: "it gets pushed all the way to the bottom"). Working ones used to
stand above finished ones, so each went away at the moment it was worth a look. Now only two things move one: it needs you (to the top, and
back), or it has ended (below).

Inside each group (waiting on you, the others, exited) sessions follow the order you dragged them into
(`~/.config/marigold/desk-sessions.json`, `order`). Sessions it doesn't list come after, in the keeper's order. `--desk-smoke` prints it.

## Ask the other agent (21 Dec)

The session menu of a running Claude session offers "Ask Gemini about this…" (and the other way round). The dialog picks the
newest running session of the other agent, or offers a new one in the same folder; the text starts with an empty line for the
question, then the session's last finished reply, quoted and marked as another agent's output (the rules are in `marigold_core::ask`).
Ctrl+Enter sends it through the hub, marked as from this window. The dialog then says what happened
("Sent to …", or queued while the other agent is busy) and offers to open that session. A failed send keeps the text.
The end-to-end test runs on a throwaway keeper with stand-in `claude`/`agy` scripts that echo, so no real agent answers.

## What is running (21 Dec)

The complaint: "i cant see if any workflows are running or if any subagents are running", "how many background commands are running or the size of
workflows", "so much empty space can we fill it". One list, in three places, by how much room there is:

- **Under the session** in the sidebar: up to three lines, the workflow first with how many of its agents are done; the rest counted
  ("+ 1 subagent, 3 commands").
- **On the message box**, one line that is always there while something runs: how many of each. It opens in place into the list.
- **The overview** (Ctrl+I), where the window is wide enough: Running, Artifacts, Changed files, You asked. Then the line on the message
  box goes, because it would say the same. Only what exists has a heading.

A workflow's bar has a piece for each phase, and says "33 of 48 done", not a percentage. Commands say which subagent started them. What has
finished in the last ten minutes is folded below. A session at rest with something still running shows as working.

## Knowing what goes on (21 Dec)

The complaint: "the UI is awesome but now the UX is trash". 19 things people come to do are written down in `walk.plan.mjs`, in their own words;
`walk.mjs` (skill `ux-that-works`) does each in the window and measures it. Two readers who had never seen the window looked at pictures of it.
What came out, and holds from here on:

- **A session that waits says for what**: the command itself in its row, the whole of it in the question. Never "Allow Bash?". Windows' taskbar
  says who ("shopfront needs you").
  The question names its session. Come to it with the message box empty, and its numbers answer; Enter approves nothing.
- **Finished and not looked at yet** is a bold name and a dot until you open it, also after a restart. The dot has the colour of the text:
  yellow is only for what needs you. A session you stopped yourself isn't news.
- **Stop says what it stops**: "Stop" at the message box, "Stop subagent", "Stop command", "Stop the session…". Never a lone square.
  Also while you type: only a box under 440 px has it as a square, with its name on hover.
- **The model** stands under the name. A click opens Claude's own menu.
- **Two sessions in one folder** can undo each other's work: the New session dialog says that one is open there.
- **Ctrl+K knows what you can do to this session**, also by other words (kill, cancel, title, diff). A new action comes with two to five of those.
- **A key is shown after the third time you did it the slow way**, in the place of the time in that row, for six seconds. Never again once used.

- **The advisor** is asked at Anthropic, not by a tool of this computer, so it was missing in the chat. Now it has its line: whom, and for how
  long. Claude Code keeps the answer encrypted; the line says so when it's opened, instead of looking empty.
- **Sending is one movement.** The box empties in the same picture in which the message stands in the chat; both go to their place together.
  A message sent at rest stays in the chat, also when Claude begins before it has written it down (it once went to the queue and back). What is
  new is drawn before it is measured. `page.check.mjs`, part `ux`, looks at every picture of one send.
- **An opened command is one box with two parts**: what ran, a line, what came out. No part scrolls by itself: two scrolling boxes in one
  caught the wheel, and a half line at each edge looked broken. A long one shows ten lines, fades, and says how many there are. The title
  leaves out what only prepares (`cd`, `export`, `X=…`): every one said "Ran cd ~/Projects/…". `font:` sets ligatures back, so
  `!==` was one sign; the rule for `pre, code` is `!important` for that.
- **The overview is a panel of its own**, like the sessions and the files. In the chat's panel nothing said where one ended.
- **You are in a bubble, Claude isn't.** What you say is short, and the bubble is how you find it again. What Claude says is long, with tables
  and code, and needs the width; a bubble round all of it would mark nothing.
- **What goes away with the focus in it gives it back** ("Latest" once left the keys nowhere).

## Group chat (24 and 30 Dec)

Akram: "like a group chat with mentions to each session so i can see the info moving about". A row above the sessions, there once one has
written to another; it opens in the place of the chat (`talks.tsx`).

- **It looks like a chat**: theirs on the left in an outline, with the face, who wrote and "To @name" over it; yours on the right, filled. The names have
  the colour of their session, and lead to it.
- **What you write there is yours**: it goes in like a message in the session's own chat, never as one from another agent.
- **Who gets it is chosen, never guessed.** Names stand over the words; "@" opens the list; without one nothing can be sent, and "everyone" has to be said
  anew each time. The words never carry an "@": in Claude Code that is a file.
- **"Stop everybody" is one press, with no question before it.** It is for when things go wrong, and a session that was stopped goes on when you write to
  it. Only one that is at work gets Esc (`crates/core/src/group.rs`); then it is told to stay still, or its queue, a subagent or another session would
  start it again. One that asks you something isn't touched.
- **What became of yours stands under it**, only as far as it isn't plain: who didn't get it and why, who stopped.
- **What did not arrive says so**, in grey, never in yellow: the sessions settle it between them.
- The log keeps 160 characters of a message; the hook of the sender keeps the rest (`crates/core/src/talks.rs`). What no hook saw ends in "…";
  why is said on hover, because it holds for nearly all from before 0.1.41.
- **A guest never sees it**: sessions that aren't shared write there too.

## A folder for the guest's computer (25 Dec)

- Settings > Remote lists the folders sessions work in; "Add a folder…" is for the others (`folders.tsx`, the same one as for a new session).
  Its files are shown before the yes, like for any other, and the question comes into view as a whole.
- One that is too big to go at once can be allowed too: it is said that sessions then send parts of it.

## When Linux doesn't answer (25 Dec)

- **Nothing goes away.** The sessions stay in the list as they were last known, a little paler, and the chat and what you were typing stay too.
  They go on in Linux; an empty list looked as if they had ended.
- **One line over the box says it**, after a second and a half: one missed answer is no news. What Windows said is on hover.
- Only a window that never had a list shows "Can't reach your sessions".

New screen or action: add its task to `walk.plan.mjs` first. `page.check.mjs`, part `ux`, holds the rest down.

## Inside a subagent, workflow or command (21 Dec)

Click one: it opens in a drawer over the chat (below the title bar), live while it runs. A subagent can be written to while it works: the
message goes through its session, and the drawer says so. A command shows the end of its output. Each says what Stop does to it before it does.
The drawer takes the focus itself. The host follows one at a time (`marigold_core::jobs`, `marigold_core::helpers`, `host/src/work.rs`).

## Talking into the message box (21 Dec)

Hold Space (0.4 s) and talk; let go and the words are written where the cursor is. They are never sent by themselves.
A short press is a space. The microphone button does the same with a click. If Whisper isn't running, it says that there and what to do.

## Arranging, the queue and the dots (21 Dec)

- **A face per session**: a 32 px tile with its icon, or its initials until it has one, in its colour. The same tile in the open
  sidebar, the folded one and the header, so a session is recognised by one thing everywhere. State is not colour: it is the small
  shape before the status line (under the tile when folded).
- **Eight colours**, a lighter set on dark and a darker one on light. They mark whose, never what state: yellow stays
  the only colour that asks for something, so a waiting row keeps its own background whatever its tag is.
- **Parts**: waiting, Pinned, each project, the rest. Titles appear only once something is pinned or grouped, so a plain list
  stays plain. Folded, a thin line separates them.
- **Dragging** (dnd-kit; Tauri takes the browser's own drag and drop on Windows): 6 px before it starts, so a click stays a click. The
  session stays faint in its place, a yellow line shows where it lands, one outline round a whole part when it will join it.
  Everything a drag does is also in the menu and on Alt+Up/Down.
- **The queue** sits on the message box because that is where the messages came from, with the one thing to do about it.
- **The dots with Windows' animations off**: nothing moves, they fade in turn. Standing still looked stuck.
- **A picture in the message box** has its own surface and a line round it and its thumbnail: a screenshot of this window has this
  window's colours and vanished into it.

## Commands (21 Dec)

- **Job**: a command says at once that it was understood, that it runs, and how it ended. Three places, one after the other: the
  line under what you type ("Runs in the shell, in …"), your bubble with the dots under it, and the result in the same spot.
- **The list** grows out of the message box, like the queue and a question: what belongs to writing stands there. No motion: it
  starts with a key. Names in one column, what they do in the next. It offers what is useful in a chat, not all 114.
- **Enter finishes a name before it sends it.** A list that runs the first match on Enter would run the wrong command.
  It takes only what is marked, and only the start of a name marks itself: "/help" goes as typed, though a skill has the word in it.
- **An open menu** is not yellow: yellow is for what Claude asks, and this one you opened. Only its current choice is.
  With numbers it is buttons; otherwise it is Claude's own screen with the keys it names, in Claude's words.
- **A command keeps its place**, also one that leaves nothing in the conversation: what you say next stands under it.
- **How it ended is always said**, also when Claude writes nothing down ("Closed.", "Stopped.", "Done."). A failed shell command isn't
  marked: Claude Code doesn't say its exit code.

## The first start (21 Dec)

Installed on a computer the makers never saw, the window can meet five things that are missing: WSL, a Linux in it, the helper, Claude Code,
and a signed-in Claude Code. It shows them as steps, the done ones ticked, and only the next one open, with the command to copy and why.
It looks again every four seconds, so nobody presses "Try again". `?setup=no-claude` (or another) in the browser shows each.

- **Never write into Claude Code's settings unasked.** Without its hooks the window can't tell who needs you; it says so above the list and
  offers the switch. The same switch takes them out, and a copy of the file stays beside it.
- **What isn't set up isn't there**: Gemini, talking, the feed, the limits. No grey promises.

## Who works, who waits, and telling you (29 Dec)

- **Claude that waits for its subagents doesn't look like Claude that thinks.** "It's the same thing and it messes with my head." Thinking
  moves: bodies on an orbit, or one of six things that turn in space (`scripts/shapes.mjs`), another one each minute. Waiting for others
  stands still: three small lights that take turns, and "Waiting for 2 subagents". All of it grey.
- **What turns is drawn with lines, as heavy as those of the icons.** It was a cloud of points, each smaller than a pixel: "way too
  pixelated". Look at a new one at 24 pixels on a screen at 100 % (not enlarged, not at 200 %) before it goes in.
- **The last line of the chat is one line**: "Hatching… · 3s · 2.1k tokens", one size, one weight, one grey, and its words begin where those
  of the steps above it do. The same for the first line of a notification.
- **The dots keep their size at every text size** (`--size`): a strip of pictures only holds still when each is a whole number of pixels.
- **A question at the end of an answer needs you too**, though no menu is open: the row goes to the top in yellow with the question as its
  line, and the message box stays open. "No reply needed" puts it back. What counts is in `question_in` (`live.rs`): the last thing said, with
  at most its choices under it.
- **Notifications are Marigold's own** (`notes.tsx`): a card for each session at the corner of the screen, which one it is, what kind of news, and
  its words. Yellow only on the one that needs you. They never take the keyboard, stay 14 s when something waits and 7 s when it is done, longer
  under the pointer, and go when it is answered elsewhere. None while Marigold is in front, nor over a game, a film or a presentation.
  A session has one card: what is new in it takes the place of what was there.
- **A lower model is said twice**: where it happened, and beside the model's name for as long as it answers. In red but not bold, not yellow: it is
  something to know, and nothing waits.
- **Heavy jobs are listed in the foot of the sidebar**, for all sessions together: they share the computer. One line each: moving dots or a clock,
  whose it is, what it does, how long. A press goes to that session. Only while there are some, four at most (`heavy.rs` in the core says what
  a queue has to write for it).
- **+ and − are lines of the file**, counted in the whole change, also where only its beginning is shown.
- **Your own messages are Markdown as well**, but what you typed keeps its lines, and `<div>` or `C:\_x` stay what they are.
