# Remote mode

One person you trust works in the sessions you choose, from their own Marigold. They need no WSL and no agent. No port is opened in your router: the two
computers meet over [iroh](https://www.iroh.computer), encrypted from end to end.

**You (the owner):** Settings, Remote. Switch it on, copy the invitation, send it. When somebody uses it, both of you see four words: if they are the
same, give them a name and let them in. Then choose what they can do in each session or project. The bottom of the session list says who is here, with
**Cut off** beside it.

**They (the guest):** Settings, Remote, paste the invitation, Connect.

| | |
|---|---|
| Can read | what you and the agent say |
| Can write | messages and pictures, and stop it |
| Can work in it | also answer its questions, see changes and files of that folder, stop what runs in the background |
| Can approve too | also say yes when it asks to run something: once, never "yes to everything" |
| Always private | never shown, whatever else is on |

By hand, also when the window is closed: `marigold-remote status`, `marigold-remote on`, `marigold-remote off`.

**What it doesn't protect you from.** Who writes to an agent makes things happen on your computer. A note tells the agent what a guest may not ask for,
but a note is not a wall. In a session that runs things without asking you, a guest's message can run something before you see it: Marigold warns you, and
you decide. Share only with somebody you would let sit at your keyboard.

`DESIGN.md` says how it is put together. Tests: `cargo test --lib`; `tests/e2e/run.py` does both sides over the internet with made-up sessions, and
`tests/e2e/window.py` works the real Windows window as a guest. `tests/e2e/attacks.py` is a guest who breaks the rules.
