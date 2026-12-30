# What Marigold reads from the terminal

A new version of Claude Code or agy can change any word on its screen without telling. So: hooks first, then the conversation's file, then a note of
our own, and the screen only for what is nowhere else, or when the rest is silent. **After an update of Claude Code run this** (about a minute, a few
tokens, in a folder Claude trusts):

```bash
CLAUDE_FOLDER=~/some/project cargo test -p marigold-core --test keeper -- --ignored --nocapture real_claude
```

| What | Where it comes from | What the screen is for |
|---|---|---|
| At work, asks, done | hooks (`live.rs`) | without hooks (`status.rs`); and when hook and screen disagree for long |
| Stopped with Esc | our own note, the file's "[Request interrupted by user]" | "Interrupted · What should…"; always for agy |
| A message that a stop gave back | its words: the file | that it stands in the prompt (`chat::stop`) |
| The queue | the file's `queue-operation` | words of what came by remote control; all of agy's |
| Tokens, model, what was said, subagents | the file, hooks | |
| The question and its choices | the screen (`chat::question`) | hooks have the question, not where the pointer is |
| An answer was taken | the screen | a number can only move the pointer: then Enter |
| Menus of commands (/model, /resume) | the screen (`chat::menu`) | nothing else tells of them |
| The mode (plan, auto…) | the screen (`mode.rs`) | the file has it only with the next message |
| A subagent's own chat in front | the screen (`helpers.rs`) | |
| May a message go in now | the screen (`chat::in_the_way`) | keys go to what is on the screen, so this one has to stay |

What only the screen says stays there. For those the tests above are the guard: they walk through a change of mode, a permission, a question of
Claude's own, the queue, menus, subagents and a stop, and fail at the word that changed.

Seen with 2.1.358: "esc to interrupt" is gone from the line that turns; a command stands between dashed lines without bars; after a change of
mode the first number only moves the pointer; a message stopped before its answer goes back into the prompt.
