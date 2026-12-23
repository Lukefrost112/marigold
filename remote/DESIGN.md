# Remote mode in the app: how it is put together

Two sides, "owner" and "guest". Everything a guest may do is decided on the owner's side; the guest's program can be changed by anybody.

- **Owner, `marigold-remote` (Linux, beside the keeper).** `serve` holds the connection and is the only thing that says yes. It has its own private
  socket (`$XDG_RUNTIME_DIR/marigold/remote.sock`, 0600) for the app: state, on, off, allow, cut, shares. It is a program of its own, so the keeper needs
  no change and no restart, and when it crashes no session is lost. The app reaches it with `marigold-remote ctl <json>` through wsl.exe, like the rest.
- **Files**, in `~/.config/marigold/remote/`, 0600: `owner.key`, `guest` (one key), `shares.json` (per session or project: see, write, answer, approve,
  run, files, pages; `away`: wait or go on; full control until a time; the private list, which beats everything). Log: `remote.log`.
- **Guest: Marigold's own window**, opened with `?remote`. The page is the same; only `bridge.ts` differs: a third `Bridge` beside `tauri` and `fake`, whose
  calls go to the guest half of this crate (iroh inside the Windows program). What isn't allowed is not drawn (`can`), and refused by the owner anyway.
  It needs no WSL and no agent on the guest's computer.
- **On the wire**: one line of JSON each, compressed by the line, `Ask` with `deny_unknown_fields`. Rows and chat items have the shape the page
  already takes, but tools go over as their one-line summary unless "Files" is on. Only what is new is sent; the guest keeps old messages.
- **Pairing**: the guest's Marigold shows a code (its key); the owner pastes it; both see the same four words; the owner presses Allow.

Rules that stay: exact name AND same folder; "not shared" and "doesn't exist" are one answer; messages from other sessions are never shown to a guest;
the note stands first in what is typed; a second plain warning for write on a session that doesn't ask; one `serve` at a time (lock); nothing said while
disconnected is sent later.

Order: 1 owner `serve` + `ctl` with tests · 2 guest bridge and window · 3 Settings > Remote, the "is here" line, Cut off · 4 questions, approve, away ·
5 pictures, running work · 6 local pages · 7 files, new sessions, restart, mode, full control. Not to be built yet: running jobs on the guest's computer.
