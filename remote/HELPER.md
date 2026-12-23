# The guest's computer as a helper (design, before it is built)

A session of the owner runs one heavy command (a build, a test) on the guest's computer. Off until the guest switches it on.

## Who does what
- **Asked by** `marigold-remote run [--get PATH]… [--wait] -- COMMAND…`, in a session's own Bash. So the output is live in the same chat, and it can be stopped as any
  command. It talks to `serve` over a socket in `~/.config/marigold/remote/` (0600). Codes: 0–255 of the command itself; 75: the helper isn't there, busy or off, and
  nothing ran. The text then says to ask the owner: wait, or run it here. It never runs it here by itself.
- **Owner's yes per project**, in Settings > Remote, with the list of files that would go. Without it: refused.
- **What goes**: `git ls-files -co --exclude-standard`, minus names that usually hold secrets (the list `owner::shared` has), minus links out of the folder. No git: refused.
  First a list of (path, size, blake3); the helper answers which it lacks; only those go, compressed. Size and time (50 KB/s) are said first; above 20 MB `--big` is needed.
- **Over the line**: the owner opens a stream on the same connection. The guest's window takes it only while its switch is on, and hands it to `marigold-remote help` in the
  guest's own Linux (wsl.exe, stdin/stdout).
- **Run there**: in `bwrap`: only /usr, /etc (some), the job's folder and a cache are there; no home, no /mnt, no Windows programs (no /run/WSL, no /init); own pids, own
  network with nothing in it but a proxy that lets package hosts through (crates.io, npm, PyPI, GitHub's downloads) and no private address. `--die-with-parent`.
  "Simple" (no bwrap): his own Linux as it is, with a warning, said yes to separately. 
- **Limits**: cores, memory, disk, minutes; only while charging; not while a game is full screen. One job at a time.
- **He sees** who started what, the command, the output, and one Stop. Both sides log.
- **Back**: only the paths of `--get`, at most 20 MB, regular files, into `~/marigold-from-guest/<project>/<time>/`, without the right to run.

## Not promised
Separation is said to hold only after `help --test` (the break-out test) has passed on that computer.
