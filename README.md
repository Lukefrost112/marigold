<h1><a href="https://lukefrost112.github.io/marigold/"><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset=".github/readme/flower-phone-dark.svg">
  <source media="(max-width: 600px)" srcset=".github/readme/flower-phone-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset=".github/readme/flower-dark.svg">
  <img src=".github/readme/flower-light.svg" width="100%" alt="Marigold. The yellow one needs you. A flower whose green petals say: needs me not. One petal is yellow and says: needs me.">
</picture></a></h1>

<p align="center"><b>Marigold is a free window for Windows that shows all your coding agents at work, Claude Code, Gemini and ChatGPT. The one that waits for you turns yellow.</b></p>

<p align="center"><a href="#install"><b>Install</b></a> &nbsp;·&nbsp; <a href="https://lukefrost112.github.io/marigold/try/?arranged"><b>Try it in the browser</b></a> &nbsp;·&nbsp; <a href="https://lukefrost112.github.io/marigold/">Website</a> &nbsp;·&nbsp; <a href="https://lukefrost112.github.io/marigold/guide.html">Guide</a> &nbsp;·&nbsp; <a href="https://github.com/Lukefrost112/marigold/releases/latest">Newest release</a></p>

<br>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="site/shots/window-dark.webp">
  <source media="(prefers-reduced-motion: reduce)" srcset="site/shots/window-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset=".github/readme/window-dark.webp">
  <img src=".github/readme/window-light.webp" width="100%" alt="A film of the Marigold window. Every session is at work. Then one, shopfront, turns yellow and moves to the top. A click opens its question, may it run git push, and a click on Yes answers it. Nothing is yellow any more.">
</picture>

<p align="center"><sub>The real window, with made-up sessions.</sub></p>

**Nothing is yellow, nobody waits.** When one has a question, it comes to the place where you write, with the whole command. `1`, `2`, `3` or a click answers it. Enter alone never says yes.

<br>

<h3><a href="https://lukefrost112.github.io/marigold/#runs"><picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/readme/plant-dark.svg">
  <img src=".github/readme/plant-light.svg" width="100%" alt="See what really runs. A plant: the flower is a workflow with 33 of 48 agents done, its buds are two helpers, its roots are commands in the background.">
</picture></a></h3>

- **Everything a session started:** subagents, workflows and background commands, each with its time and a Stop of its own.
- **What each one is doing,** in a few words of its own, under its name. No need to open it.
- **What it made:** changes line by line, pages, pictures and documents, beside the chat.

<br>

<h3><a href="https://lukefrost112.github.io/marigold/guide.html"><picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/readme/closed-dark.svg">
  <img src=".github/readme/closed-light.svg" width="100%" alt="Close the window. They keep working. The window folds away, and the sessions under it, footbridge, notes and research, go on.">
</picture></a></h3>

The sessions live in Linux, in WSL, and the window only shows them. Close it, or let it crash: they go on. After a restart of the computer, it offers to open them again. And the terminal is always there:

```sh
marigold ls                 # who is doing what
marigold attach footbridge  # the same session, in any terminal
```

<br>

### And the small things

<table>
<tr><td nowrap><kbd>Ctrl</kbd> <kbd>K</kbd></td><td>finds a session, or a page, picture or file that any of them made, however long ago</td></tr>
<tr><td nowrap><kbd>Shift</kbd> <kbd>Tab</kbd></td><td>sets how free it is: manual, accept edits, plan, auto</td></tr>
<tr><td nowrap><kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>R</kbd></td><td>brings back old conversations, also those from before Marigold</td></tr>
<tr><td nowrap>Hold <kbd>Space</kbd></td><td>and speak. The words are written on your own computer, with whisper.cpp, after a <a href="https://lukefrost112.github.io/marigold/guide.html#talk">one-time setup</a></td></tr>
<tr><td nowrap>Remote</td><td>lets one person you trust <a href="https://lukefrost112.github.io/marigold/guide.html#remote">work in the sessions you choose</a>, from their own Marigold, and lets their computer <a href="remote/HELPER.md">run a heavy build</a> for you if they switch that on. Off until you switch it on</td></tr>
<tr><td nowrap>Drag</td><td>sessions into projects. Give them colours, icons and pins. One doesn't move because it finished</td></tr>
</table>

<br>

<h3 id="install"><a href="#install"><picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/readme/needs-you-dark.svg">
  <img src=".github/readme/needs-you-light.svg" width="100%" alt="Install. Now it needs you. A flower whose petals are all yellow and say: needs me.">
</picture></a></h3>

Open your Linux (WSL) and paste:

```sh
curl -fsSL https://lukefrost112.github.io/marigold/install.sh | sh
```

Then open **Marigold** from the Start menu. After that it updates itself: it asks GitHub for a newer release when it opens and every three hours, sends nothing about you, and shows a button when the new one is ready (Settings > Updates turns this off). No WSL yet, or something doesn't work? The [guide](https://lukefrost112.github.io/marigold/guide.html) starts from nothing.

**It needs** Windows 11, or 10 from version 2004 (64-bit Intel or AMD), with WSL 2, and in that Linux [Claude Code](https://code.claude.com/docs/en/setup), Google's [Antigravity CLI](https://antigravity.google/docs/cli/install) (`agy`, Gemini), OpenAI's [Codex CLI](https://developers.openai.com/codex/cli) (ChatGPT), or several of them.

**It needs not** your money, an account or an administrator. Marigold itself reports nothing, and connects to the internet only when you switch on Remote.

> [!NOTE]
> The window isn't signed, so Windows may call the publisher unknown, and a PC with Smart App Control on won't start it.

<details>
<summary><b>What the installer does to your computer, and how to remove it</b></summary>
<br>

| | |
|---|---|
| Linux | `marigold`, `marigold-keeper` and `marigold-remote` in `~/.local/bin` |
| Windows | the window in `%LOCALAPPDATA%\Programs\Marigold`, and a line in the Start menu. No administrator |
| Claude Code | hooks in `~/.claude/settings.json`, after it asked you. The file from before Marigold is kept beside it |
| Antigravity (Gemini) | one entry, `marigold-status`, in `~/.gemini/config/hooks.json`, after it asked you. The file from before Marigold is kept beside it |
| Codex (ChatGPT) | hooks in `~/.codex/hooks.json`, after it asked you. Codex then asks you itself whether they may run |
| Internet | the installer downloads the release and compares it with its checksums. Marigold itself has no account, reports nothing, and connects only when you switch on Remote. Claude Code, Antigravity and Codex connect as they always do, and Marigold asks `agy` and `codex` every ten minutes how much is left; a web page Claude made for you may load fonts or scripts from a few known addresses when you open it |

To remove it:

```sh
curl -fsSL https://lukefrost112.github.io/marigold/install.sh | sh -s -- --remove
```

</details>

<br>

## How it's built

| Folder | What |
|---|---|
| [`crates/core`](crates/core) | The Linux half, in Rust. `marigold-keeper` holds the sessions, each in a terminal of its own, and answers on a socket in your user's folder. `marigold` is the command, the hooks and the MCP server |
| [`app`](app) | The window: React, in a Tauri frame ([`src-tauri`](app/src-tauri)). It talks to the keeper through `wsl.exe` |
| [`remote`](remote) | Remote: the sessions you share, and the line to somebody else's. [How](remote/DESIGN.md) |
| [`site`](site) | The website |

Claude Code runs unchanged: Marigold starts the `claude` you have, reads the conversation from the files it writes, and types into its terminal as you would.

You can work on the window without Windows, WSL or Claude, because in a normal browser it runs with made-up sessions:

```sh
cd app && npm ci && npm run dev    # then open http://localhost:1420
```

[CONTRIBUTING.md](CONTRIBUTING.md) has the rest: building it, the checks, and how a change should look.

## The rules behind it

How it looks and behaves, and why, is in [app/DESIGN.md](app/DESIGN.md). The general part became two skills that Claude Code can use for your app too: [**not-vibe-coded**](https://github.com/Lukefrost112/not-vibe-coded) for looks and [**ux-that-works**](https://github.com/Lukefrost112/ux-that-works) for behaviour.

## Licence

[MIT](LICENSE). Every release has the licences of what's in it. Marigold is a student project; it isn't made by or connected to Anthropic, who make Claude and Claude Code, to Google, who make Gemini and Antigravity, or to OpenAI, who make ChatGPT and Codex.
