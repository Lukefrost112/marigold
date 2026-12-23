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

Not there: a terminal, the mode, new sessions, limits, local pages such as plan reviews, and running jobs on the guest's computer.
