# Marigold

**Your coding agents (Claude Code, Gemini) in one window. The one that needs you turns yellow.**

[Website](https://lukefrost112.github.io/marigold/) · [Try it in the browser](https://lukefrost112.github.io/marigold/try/?arranged) · [Guide](https://lukefrost112.github.io/marigold/guide.html) · [Newest release](https://github.com/Lukefrost112/marigold/releases/latest)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/shots/window-dark.webp">
  <img src="site/shots/window-light.webp" alt="The Marigold window: a list of sessions, where one is yellow because it has a question, and the conversation with another">
</picture>

Marigold is a window for Windows. The sessions run in Linux, in WSL, and go on when you close it.

- **Who needs you, at a glance.** A question comes to the place where you write, with the whole command. 1, 2, 3 or a click answers it. Enter alone never says yes.
- **What really runs.** Subagents, workflows and background commands, each with its time, and a Stop of its own.
- **Beside the chat:** the changes line by line, the pages and pictures Claude made, your own terminal.
- **Your order:** projects, colours, icons, pins. A session doesn't move because it finished.
- **Old conversations** come back with Ctrl+Shift+R, also those from before Marigold.
- **Talk:** hold Space and speak. The words are written on your own computer, with whisper.cpp, after a [one-time setup](https://lukefrost112.github.io/marigold/guide.html#talk).
- **From a terminal too:** `marigold new`, `ls`, `attach`, `send`, in any Linux.

## Install

You need Windows 11, or 10 from version 2004 (64-bit Intel or AMD), with WSL 2, and [Claude Code](https://code.claude.com/docs/en/setup) or Google's [Antigravity CLI](https://antigravity.google/docs/cli/install) (`agy`, Gemini) in that Linux, or both. Open your Linux and paste:

```sh
curl -fsSL https://lukefrost112.github.io/marigold/install.sh | sh
```

Then open Marigold from the Start menu. No WSL yet, or something doesn't work? The [guide](https://lukefrost112.github.io/marigold/guide.html) starts from nothing.

The same line updates it. To remove it:

```sh
curl -fsSL https://lukefrost112.github.io/marigold/install.sh | sh -s -- --remove
```

### What that does to your computer

| | |
|---|---|
| Linux | `marigold` and `marigold-keeper` in `~/.local/bin` |
| Windows | the window in `%LOCALAPPDATA%\Programs\Marigold`, and a line in the Start menu. No administrator |
| Claude Code | hooks in `~/.claude/settings.json`, after it asked you. The file from before Marigold is kept beside it |
| Antigravity (Gemini) | one entry, `marigold-status`, in `~/.gemini/config/hooks.json`, after it asked you. The file from before Marigold is kept beside it |
| Internet | the installer downloads the release and compares it with its checksums. Marigold itself never connects, has no account and reports nothing. Claude Code and Antigravity connect as they always do, and Marigold runs `agy usage` every ten minutes to show how much is left; a web page Claude made for you may load fonts or scripts from a few known addresses when you open it |

The window isn't signed, so Windows may call the publisher unknown, and a PC with Smart App Control on won't start it.

## How it's built

| Folder | What |
|---|---|
| [`crates/core`](crates/core) | The Linux half, in Rust. `marigold-keeper` holds the sessions, each in a terminal of its own, and answers on a socket in your user's folder. `marigold` is the command, the hooks and the MCP server |
| [`app`](app) | The window: React, in a Tauri frame ([`src-tauri`](app/src-tauri)). It talks to the keeper through `wsl.exe` |
| [`site`](site) | The website |

Claude Code runs unchanged: Marigold starts the `claude` you have, reads the conversation from the files it writes, and types into its terminal as you would.

You can work on the window without Windows, WSL or Claude, because in a normal browser it runs with made-up sessions:

```sh
cd app && npm ci && npm run dev    # then open http://localhost:1420
```

[CONTRIBUTING.md](CONTRIBUTING.md) has the rest: building it, the checks, and how a change should look.

## The rules behind it

How it looks and behaves, and why, is in [app/DESIGN.md](app/DESIGN.md). The general part became two skills that Claude Code can use for your app too: [not-vibe-coded](https://github.com/Lukefrost112/not-vibe-coded) for looks and [ux-that-works](https://github.com/Lukefrost112/ux-that-works) for behaviour.

## Licence

[MIT](LICENSE). Every release has the licences of what's in it. Marigold is a student project; it isn't made by or connected to Anthropic, who make Claude and Claude Code, or to Google, who make Gemini and Antigravity.
