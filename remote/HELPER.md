# The guest's computer as a helper

A session of the owner runs one heavy command (a build, a test) on the guest's computer. Off until the guest switches it on.

## How a job goes
1. A session runs `marigold-remote run [--only PATH]… [--get PATH]… [--big] -- COMMAND…` in its own Bash (`run.rs`). So its output is live in the same chat, and it is stopped as any command is.
2. `serve` looks if there is a guest, if they help, and if the owner allowed this project (Settings > Remote; the files are shown before that yes).
3. It opens a stream on the line that is there already. The guest's program (`lend.rs`) decides by its own switches: on, this project, charging, nothing full screen, no other job.
   Nothing the owner's side says can change those; it can only ask.
4. The guest's program starts `marigold-remote help` in the guest's Linux (`help.rs`), which makes the space and runs the command in it.
5. The files are listed with their size and hash; only what the helper lacks goes over, packed. What was built stays there, so the next run is quicker.
6. The command's code comes back. **75** means it didn't run or didn't finish; the text says to ask the person: wait, or run it here? It is never run here instead by itself.

## What goes, what comes back
- Files under git, or new and not ignored, that are inside the folder. Not: names that usually hold secrets (`.env`, keys, logins; code that is only about them, like `PdfPasswordDialog.kt`, goes, unless it has something in quotes that looks like a key), links out of the folder, anything ignored.
  At most 20,000 files and 400 MB; above 20 MB it wants `--big`, as the line does about 50 KB a second.
- `--only` sends just the files and folders it names, for a project that is too big. The same rules hold for them, and the yes is still for the whole project.
  The copy there becomes what was sent, so name the same ones each time.
- Back only what `--get` names: files, 20 MB at most, into `~/marigold-from-guest/<project>/<time>/`, without the right to run. They're somebody else's: look before you use them.
- A yes for a project is a **copy of it on the guest's computer**. It can't be taken back.

- What a job prints is the guest's computer speaking, in the owner's chat. The first line says so to the agent; the owner's own turn has no hook that would stop it from acting on it.

## The space of its own
Made with bubblewrap (0.8 or newer) from nothing: `/usr` and a few files of `/etc`, the tools in `~/.cargo/bin`, `~/.rustup`, nvm, bun and go to read, and one folder for each project. Not there: the home
folder, Windows' drives and programs, other programs, the network. Packages come through a small proxy that knows seven addresses (crates.io, npm, yarn, PyPI, Go) and refuses private ones. System
calls that a build doesn't need are off.

`marigold-remote help --test` tries twelve ways out, on the computer itself. Without that test passed the switch stays off, and it's asked for again when the program changes. It finds what it looks for: a fault in
Linux could still let a job out. If it can't be separated, nothing runs. Without a space of its own is a second choice, behind a warning, and never taken by itself.

The tools have to be there: a project in Rust needs Rust in the guest's Linux.

## How it ends
Processors, memory, disk and minutes have a limit. The guest's **Stop**, the charger pulled out, something full screen, the session's own stop, sharing switched off, either window or program killed, a broken line (after
about half a minute): each ends all that the job started, also what it put in the background. Both sides write down who asked for what: `~/.local/state/marigold/remote.log`, and `helper.log` with the guest's key.

## Tests
`tests/e2e/helper.py` (one computer, two homes, jobs that misbehave), `helper-line.py` (the line falls silent), `helper-window.py` (two real windows, through `wsl.exe`).

**What the package proxy can't see.** It lets a connection through by the host's name and address. Behind that address can be a server that also serves other sites, and what is asked for inside the encrypted connection is not visible to
it. So a job that means harm might reach such a site from your address. It has no files of yours to send there. With no network at all no build could fetch its packages.
