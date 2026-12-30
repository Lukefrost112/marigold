# Working on Marigold

Bug reports and pull requests are welcome. For anything bigger than a fix, open an issue first, so nobody builds something that then doesn't fit.

## The window, with made-up sessions

This needs only Node 22 or newer. No Windows, no WSL, no Claude.

```sh
cd app
npm ci
npm run dev        # http://localhost:1420
```

`src/fake.ts` makes the sessions up. Words in the address change what you see: `?busy` (much is running), `?arranged` (projects and colours), `?setup=no-claude` (first start, one step missing), `?first`, `?queue`, `?away`, `?over`. The list is at the top of that file.

## The whole app

In WSL or another Linux, with [Rust](https://rustup.rs):

```sh
sudo apt install build-essential musl-tools gcc-mingw-w64-x86-64
rustup target add x86_64-unknown-linux-musl x86_64-pc-windows-gnu
scripts/release.sh                 # everything a release has, in dist/
MARIGOLD_FROM="file://$PWD/dist" sh site/install.sh
```

The last line installs your build in place of the released one. Sessions that are running keep their old service until you end them.

**Before you test the service**, know that `marigold keeper stop` ends every session on this computer. A second service that touches nothing of yours: `MARIGOLD_SOCKET=/tmp/mine/keeper.sock marigold-keeper`, and the same variable for `marigold`.

## Checks

| | |
|---|---|
| `cd app && npx tsc --noEmit && npm test` | Types and logic |
| `cd app && npm run build && npm run check` | The page in a real browser: every key, every state. `THEME=dark` or `light`. The first time: `npx playwright install chromium` |
| `cd app && npm run walk` | Presses, types and switches at random for a minute while answers come late, and says what broke. `npm run walk -- 60 7,8,9` for other walks |
| `cargo test -p marigold-core` | The service, the hooks, the reading of conversations |
| `cd app/src-tauri && cargo test -p marigold-host` | The Windows half's logic |
| `node site/check.mjs` | The website, at five widths. New pictures of the window for it: `node site/shots.mjs` |

GitHub runs all of these for a pull request.

## What we look at in a change

- **[app/DESIGN.md](app/DESIGN.md) comes first.** Yellow only means "this needs you" or "do this". Three text sizes, two weights, one curve for motion. If a change needs a new rule, write the rule there.
- **Words are in `app/src/words.ts`**, short and plain. An error says what happened and what to do.
- **Nothing personal in tests and made-up data:** no real names, paths or conversations.
- **It never says yes for you.** No change may answer a question of Claude's without the person, or send something they didn't send.
- **It never connects.** The app makes no requests of its own, and its content policy keeps it that way.
- One change per pull request, with the reason in its text. A picture if something looks different.

## Off unless you make a file for it

In `~/.config/marigold`: `pace` (an empty file) shows a daily pace next to the week's use.

## A release

A release and `site/install.sh` on `main` reach every open Marigold within hours, unattended. So a new window has to work with a keeper from before, and both are tried on a real computer first.

Raise the version in `Cargo.toml`, `app/package.json`, `app/src-tauri/Cargo.toml` and `app/src-tauri/tauri.conf.json`, then push a tag such as `v0.2.0`. GitHub builds it with `scripts/release.sh` and makes the release.
