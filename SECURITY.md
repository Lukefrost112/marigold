# Security

Marigold types into terminals and shows what an AI wrote, so mistakes here matter. Please report one [privately on GitHub](https://github.com/Lukefrost112/marigold/security/advisories/new), not as an issue.

What helps: what somebody could do with it, the steps, and what `marigold version` prints. We're students, so an answer can take a few days. The newest release is the one that gets fixes.

What it's built on:

- The service listens on a socket in your user's own folder. It opens no port.
- Remote is off until you switch it on. Then one person, whose key you said yes to, reaches the sessions you chose, over an encrypted connection. What they may do is checked on your computer ([how](remote/DESIGN.md)). A guest who may write can still talk an agent into things: share only with somebody you trust.
- The window never answers a question of Claude's by itself.
- It updates itself unless you switch that off (Settings > Updates): it asks GitHub which release is the newest and runs [the installer](site/install.sh), which checks the files against the release's SHA-256 sums. The sums come from the same place as the files: they catch a broken download, not somebody who took over our GitHub account. Releases aren't signed yet.
- Pages that Claude made are shown in a closed frame, away from the app and your sessions, and links in them ask first.
