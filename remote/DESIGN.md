# Remote mode: how it is put together

Two sides, "owner" and "guest". Everything a guest may do is decided on the owner's side; the guest's program can be changed by anybody.

- **Owner, `marigold-remote` (Linux, beside the keeper).** `serve` holds the connection and is the only thing that says yes. It reads `shares.json` again
  before every answer, so a change counts at once. It is a program of its own: the keeper needs no change and no restart, and when it crashes no session
  is lost. `ctl '<json>'` is what the window calls through wsl.exe: it changes the files, starts `serve` when sharing is on, and answers with everything
  the page shows. No socket. After an update `serve` hands over to the new program by itself.
- **Files**, in `~/.config/marigold/remote/`, 0600: `owner.key`, `guest.json` (one name and key), `shares.json` (per session or project what they can do;
  `away`; full control until a time; the private list, which beats everything), `state.json` (what the window shows), `lock`, `pictures/`. The log is
  `~/.local/state/marigold/remote.log`.
- **Guest: Marigold's own window**, the page loaded with `?remote`. `remote.ts` is a third `Bridge` beside `tauri` and `fake`; its calls go to
  `guest.rs`, inside the Windows program. What isn't allowed is not drawn (`can`), and refused by the owner anyway.
- **On the wire**: one line of JSON each (`wire.rs`), `Ask` with `deny_unknown_fields`. Rows and chat items have the shape the page already takes. Tools go
  over as one line without commands or paths unless "files" is on (`show.rs`). Only what is new is sent.
- **Letting in**: the invitation is the owner's public key. Whoever has it can knock, once at a time; both sides then see four words made from both keys,
  and nothing is told before the owner says yes. After that, only that key is let in.

Rules that stay: exact name AND same folder; "not shared" and "doesn't exist" are one answer; messages from other sessions are never shown to a guest;
the note stands first in what is typed; a second plain warning before write on a session that doesn't ask; a question we can't name counts as a
permission; never "don't ask again", "accept all" or auto mode from a guest; one `serve` at a time; nothing said while disconnected is sent later.

**Pages** (`pages.rs` at the owner, `door.rs` at the guest). A plan in Plannotator, or what a background command serves, opens in the guest's own browser. Each
request is a stream of its own on the same connection. Only a port that a process under that session listens on, and of those only Plannotator and what
is under a background command: a session's tool servers can have pages about everything. Of Plannotator only the plan and its answer pass; the answer is
written again, with the note and without the mode the page would set ("accept edits"). The door answers only to its own name (`page.marigold.localhost`),
so another web site can't answer a plan. What never changes (`immutable`) is kept at the guest: 1.3 MB is half a minute through a relay.

**New sessions and starting again**: always Claude in Manual, whatever the owner's settings say. New ones only in a project where the owner said so,
and, while full control lasts, where the guest sees a session and no private one is (its files would come along); six an hour, and with the guest's name in front, so a taken name says nothing.

Not there: a terminal, the mode, and limits.
- **A guest's turn** (`crates/core/src/guard.rs`): what a guest writes marks the session's program (`turn/<pid>`), and its `PreToolUse` hook then denies the known
  commands, in every mode, until the owner writes there. A prompt that starts with `[` or `<` (another session, a notification) doesn't end it.
- **Kept for the owner** (`keep.rs`): with "go on", after a minute the "No" is pressed for a question the guest can't answer, it is put in `kept.json` first, and the
  session is told that it isn't decided. Never a yes. One without a "No" waits.
- **Projects** share the sessions they had when it was said (`Share::knew`); later ones only with the switch. Private ones are followed through a rename (`Rights::follow`).
- **Every command has a rule**: `app/src/remote.test.ts` fails when the window learns one that a guest's side says nothing about.

## Since 0.1.31: what a review found
A second pair of eyes attacked 0.1.30 with a changed guest. `tests/e2e/attacks.py` does the same again (`examples/hostile.rs` is that guest). What follows from it:
- **One gate, for this guest, at the last moment** (`Now::of`, `act`). What reaches a session waits for its turn first and asks for the rights after that. A page's request asks again once its body is there.
- **Ending doesn't depend on the guest** (`hello`): beside the conversation, something looks twice a second whether they are still let in. A guest who stops reading holds up only their own messages.
- **Whose words these are fails towards the guest** (`remote::theirs`): the note counts wherever it stands. Claude Code writes "[Image #1]" before a message with a picture.
- **A path of a picture is broken up** in what a guest writes (`no_pictures`): Claude Code attaches such a line by itself, from anywhere, with no tool and no question.
- **The log** takes 1000 characters a line and 200 lines a minute from a guest, and keeps ten files. What doesn't fit isn't done.
- **Remove** takes everything away that was allowed, for the same key too. **A private session** keeps that through a new name while nothing is shared (`remote::renamed`).
- **Private is the conversation**, not only the name and the program (`Rights::talks`, `live::talk`): ended and opened again under another name, a fork, what comes after `/clear` (`remote::goes_on`, said by the hook), and one chosen inside a shared session. One that goes on with "the last one" isn't there for the guest until its hook says which that is. A session started with what a private one said ("ask another agent") is private. The owner's "not private" counts for that program and the conversation it is in (`Rights::opened`), never for an older one that had the same name, nor for the one a fork comes from.
- **What comes by itself** (a command that ended, another session's message) is the guest's once a guest wrote in that program, until the owner writes again.
- **Not covered:** without Marigold's hooks, `/clear` and `/resume` inside a session aren't seen. Nor is a fork of a private conversation started by hand through a shell (`sh -c "claude --fork-session …"`), nor a new conversation under a private name that began after Linux started anew and ended before anybody opened the share page, when it is opened under another name. Private sessions that ended before 0.1.33 are private by name only.
- **A page** is reached on the exact address its program listens on.

## Trust Me Bro 😂
The owner lets the guest decide like themselves, for 12 hours or until they end it (`Rights::trust`, "Trust Me Bro 😂" in Settings; its name is the owner's joke, the warning under it is not). Off for everybody new; gone with Cut off, Remove, another guest and its time. It is for the guest's computer (its key), and no session can switch it on.
- **Everything goes through but what is the owner's own** (`guard.rs`, `personal`; decided by the owner, 24 Dec 2026): the house network and every `ssh`; keys, logins and secrets; mail, notes, calendar, chats and the like, also as connected services; private files (`is_private`: documents, pictures, browsers, what agents remember, other people's folders, names like "taxes"); what could break the computer (below) or using its screen; what Marigold shares; private sessions. Without the switch it is the other way round: the known dangerous things are stopped, publishing among them.
- **As if they sat at the computer** (the owner, 24 Dec 2026): files outside projects are open too, but for the private ones, and so are installs. As root only looking and installing by name from the system's own sources (`safe_as_root`); not removing, a file, an address or other settings. Stopped: disks, services, what runs when the computer starts, deleting outside projects, and a download that runs unseen (`curl … | sh`), but for well known installers.
- **What the window opens** (`owner::shared`): without trust, files of the session's folder. With it also what the session itself may read in the home folder, `/tmp` and `/mnt` (`guard::may_open`): agents put their pictures in a scratch folder. Never a name that looks like a secret, and nothing of `/proc` or the system.
- **What only looks like it** (`said_apart`, `without_searches`, `a_shell_reads`): a quoted text begins no command unless a shell reads it, `sed '/^a$/d'` names no folder, and `curl … | python3 -c '…'` runs no download. What a session's own commands printed is its own, and so are its plans (`its_own`); the rest of the conversations isn't. When something is stopped that shouldn't be: put it in `what_only_looked_private`, and replay a day of real commands (`guard::tests::replay`).
- **Private folders and single files opened for work:** one in a line in `~/.config/marigold/remote/open`. A folder with a dot in its path stays shut; a file there can be named by itself. The owner writes it; a guest's turn can't.
- **The same as the owner** (`remote::same`): with the key of the guest's computer in `~/.config/marigold/remote/same`, the hook looks at nothing in their turns: keys, private sessions and the house network too. Whoever gets onto that computer then has all of it. The owner writes the file by hand; no window offers it, and a trusted guest's turn can't write it. It counts only while the guest is trusted, so Cut off, the end of the trust and another guest end it. Deleting the file brings the checks back at the next tool call.
- **Code isn't a command** (`apart`, `in_code`): in a Python program `/` is a division and `pass` no program. There only the places, computers and programs it names count. A folder above a private one is refused only to programs that take in all below it (`SWEEPS`).
- **Not personal, and stopped all the same:** an agent started by itself (`claude -p`: it would ask in the owner's name; `marigold new` is the way), Claude's own messages to other sessions, for the same reason, and deleting a whole project. A timer says in its first line that it is the guest's.
- **Read from the disk at every tool call** (`remote::trusted`), so ending it holds in the middle of a turn. What can't be read is a no. The words of a message never count.
- **A project** is a folder from the window's projects, one where a session runs that isn't private, or any folder in `~/Projects`, `~/code` and the like (`near`), also a new one; not a link there. All of them at once (`~/Projects/*`) only while no private session has its folder there. A session they start is called `NAME-guest`, or "there is one already" would tell of a private one. Never a home folder, and never the folder of a private session, one above it or one in it.
- **A message goes on as the guest's.** The session that gets it would otherwise do what this one may not. The program that sends it puts a line before its text (`PASSED_ON`), and the hook of the session that gets it takes that turn as the guest's, also in the middle of one (`mailed`). Nothing is kept, so nothing can be mixed up or stay behind. A message is sent at once and not from the background (`goes_on`): it could go out in the owner's next turn. In a guest's turn messages go by `marigold send` and not by the hub's tool: in a session from before an update that tool is still the old one. Only to Claude sessions, which have the hook, and never to a private one: that gets the same words as a session that isn't there. `marigold ls` leaves private ones out and doesn't say so; `peek` and `kill` know them no more than a name that isn't there.
- **Answers:** in a turn of their own, once it has begun (`guests_turn`), the guest answers questions and permissions, one at a time. A word of theirs into the owner's turn doesn't make its question theirs. Never "don't ask again", and no freer mode.
- **A session in the home folder** has no project of its own, so nothing in the home folder counts as its own in a guest's turn, trusted or not.
- **Not covered:** as before, a program that a session runs can do all of this. The folder of a private session that has ended is known only while the keeper lists it.

## The guest's computer runs a job
A part of its own: [HELPER.md](HELPER.md). A guest's turn may ask for it (`marigold-remote run`), as it only reaches the guest's own computer with files the owner let go there.

## Since 0.1.29
- **Asking for more.** What a guest isn't allowed is shown faint, and leads to "Ask". One question per session and right in `wishes.json`; a no is kept, so the same thing isn't asked twice.
- **The guest's key** is in Windows' Credential Manager ("Marigold remote guest"). An older `guest.key` moves there once. Where Windows takes none, the file stays.
- **Whose turn it is** stands with the hooks' status files, under the program's number and the time it began, so a restart can't leave a session in a guest's turn.
- **After a "No"** real Claude tells no hook. The screen's "Interrupted" ends the waiting, and the note to go on is typed only while that is what the screen shows.
