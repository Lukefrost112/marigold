# Remote mode, prototype

A guest reads and writes in the sessions the owner shares. Nothing is shared until the owner starts it and types `yes`.

Owner, in a terminal: `marigold-remote share --with <name> --write <session,session> --see <session>`. Ctrl+C cuts the guest off.
`marigold-remote forget` forgets the guest, so the next one is asked for again.

Guest: their program is built with the owner's address in it: `MARIGOLD_OWNER=$(marigold-remote id) cargo build --release --target x86_64-pc-windows-gnu`.

What a guest can do is decided on the owner's side only (`src/owner.rs`): list what is shared, follow one chat (what was said, no tools), send one
message with a fixed note in front. The log is `remote.log` beside the keeper's.
