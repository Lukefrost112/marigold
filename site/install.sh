#!/bin/sh
# Marigold: install or update. Run it inside your Linux (WSL), as yourself, not with sudo:
#
#   curl -fsSL https://lukefrost112.github.io/marigold/install.sh | sh
#
# What it does, and nothing else:
#   1. downloads the newest release from GitHub and checks it against its SHA-256 sums
#   2. puts `marigold` and `marigold-keeper` into ~/.local/bin
#   3. puts the window into %LOCALAPPDATA%\Programs\Marigold, with an entry in the Start menu
#   4. asks before it adds hooks to the settings of Claude Code and Antigravity (Gemini), whichever is here:
#      that is how the window knows who needs you
#
# Take it off again:  curl -fsSL https://lukefrost112.github.io/marigold/install.sh | sh -s -- --remove
#
# Without questions: MARIGOLD_HOOKS=yes or MARIGOLD_HOOKS=no before `sh`.
set -eu

REPO=Lukefrost112/marigold
FROM=${MARIGOLD_FROM:-https://github.com/$REPO/releases/latest/download}
BIN=${HOME:?}/.local/bin

say() { printf '%s\n' "$*"; }
stop() { printf 'Marigold: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || stop "$1 is missing. On Debian and Ubuntu: sudo apt update && sudo apt install -y ${2:-$1}"; }
# A yes or no from the person, also when this script comes through a pipe. No terminal: no.
ask() {
  { true </dev/tty; } 2>/dev/null || return 1
  printf '%s [Y/n] ' "$1" >/dev/tty
  read -r answer </dev/tty || return 1
  case $answer in ""|y|Y|yes|Yes|YES) return 0 ;; *) return 1 ;; esac
}

# Everything stands in main, so that a download cut short runs nothing.
main() {
  [ "$(uname -s)" = Linux ] || stop "this runs inside Linux. In Windows, open your Linux from the Start menu first."
  [ "$(id -u)" != 0 ] || [ "${MARIGOLD_ROOT:-}" = yes ] || stop "run it as yourself, not as root: Claude Code and your sessions belong to your user."
  WSL=no
  if grep -qi microsoft /proc/version 2>/dev/null && [ -n "${WSL_DISTRO_NAME:-}" ]; then WSL=yes; windows_places; fi
  case ${1:-} in
    "") install ;;
    --remove) remove ;;
    *) stop "unknown: $1 (there is only --remove)" ;;
  esac
}

# Where Windows keeps programs. The full paths work also when Windows' own PATH isn't passed on to Linux.
windows_places() {
  command -v wslpath >/dev/null 2>&1 || stop "wslpath is missing, so this WSL is very old. In PowerShell: wsl --update"
  SYS=
  for d in /mnt/c /c "$(wslpath 'C:\' 2>/dev/null || true)"; do
    [ -x "$d/Windows/System32/cmd.exe" ] && { SYS=$d/Windows/System32; break; }
  done
  [ -n "$SYS" ] || stop "can't find Windows from here (C: isn't mounted in Linux)."
  local_app=$(cd "$SYS" && ./cmd.exe /d /c 'echo %LOCALAPPDATA%' 2>/dev/null </dev/null | tr -d '\r') || local_app=
  case $local_app in ?:\\*) ;; *) stop "Linux can't start Windows programs here. In /etc/wsl.conf, [interop] enabled must not be false." ;; esac
  APP="$(wslpath "$local_app")/Programs/Marigold"
}
powershell() { (cd "$SYS" && ./WindowsPowerShell/v1.0/powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$1" </dev/null | tr -d '\r'); }

install() {
  [ "$(uname -m)" = x86_64 ] || stop "there are only programs for x86_64 so far, and this is $(uname -m)."
  need curl; need tar; need sha256sum coreutils
  tmp=$(mktemp -d)
  trap 'rm -rf "${tmp:?}"' EXIT
  say "Downloading Marigold"
  files="marigold-linux-x86_64.tar.gz"
  [ $WSL = yes ] && files="$files marigold-windows-x86_64.tar.gz"
  for f in SHA256SUMS $files; do
    curl -fSL --retry 3 --progress-bar -o "$tmp/$f" "$FROM/$f" || stop "could not download $FROM/$f"
  done
  for f in $files; do
    (cd "$tmp" && grep " $f\$" SHA256SUMS | sha256sum -c - >/dev/null 2>&1) || stop "$f is not the file that was released. Nothing was installed."
  done

  tar -xzf "$tmp/marigold-linux-x86_64.tar.gz" -C "$tmp"
  mkdir -p "$BIN"
  for p in marigold-keeper marigold; do
    # In one step, so that one that runs goes on as it is.
    cp "$tmp/$p" "$BIN/.$p.new" && chmod 755 "$BIN/.$p.new" && mv -f "$BIN/.$p.new" "$BIN/$p"
  done
  "$BIN/marigold" where >/dev/null || stop "it was installed, but it doesn't start here."
  say "In Linux:   $BIN/marigold"

  if [ $WSL = yes ]; then
    tar -xzf "$tmp/marigold-windows-x86_64.tar.gz" -C "$tmp"
    mkdir -p "$APP"
    # Windows lets a program that runs be renamed, not overwritten.
    # The one set aside last time may still be open; then this one gets a name of its own.
    rm -f "$APP"/marigold.exe.old* 2>/dev/null || true
    aside=$APP/marigold.exe.old; [ -e "$aside" ] && aside=$aside-$(date +%s)
    [ -f "$APP/marigold.exe" ] && mv -f "$APP/marigold.exe" "$aside"
    rm -f "$aside" 2>/dev/null || true
    ls "$APP"/marigold.exe.old* >/dev/null 2>&1 && OPEN=yes   # Windows keeps the file of a window that is open
    cp "$tmp/marigold.exe" "$APP/marigold.exe"
    cp "$tmp/WebView2Loader.dll" "$APP/WebView2Loader.dll" 2>/dev/null || [ -f "$APP/WebView2Loader.dll" ] || stop "could not write to $APP"
    # Which Linux it belongs to: there may be more than one.
    "$BIN/marigold" where > "$APP/place.json"
    powershell '$w = New-Object -ComObject WScript.Shell; $s = $w.CreateShortcut([Environment]::GetFolderPath("Programs") + "\Marigold.lnk"); $s.TargetPath = $env:LOCALAPPDATA + "\Programs\Marigold\marigold.exe"; $s.WorkingDirectory = $env:LOCALAPPDATA + "\Programs\Marigold"; $s.Description = "Your Claude Code sessions in one window"; $s.Save()' >/dev/null || say "(The entry in the Start menu could not be made.)"
    say "In Windows: Marigold, in the Start menu"
  else
    say "This Linux isn't WSL, so there is no window: use marigold new, ls and attach."
  fi

  case ${MARIGOLD_HOOKS:-ask} in
    yes) "$BIN/marigold" setup ;;
    no) ;;
    *)
      if "$BIN/marigold" where | grep -q '"hooks":true\|"agy_hooks":true'; then "$BIN/marigold" setup >/dev/null || true   # by today's name
      elif ask "Let your agents tell Marigold when they need you? This adds hooks to the settings of Claude Code and Antigravity, whichever is here (a copy of each file is kept)."; then "$BIN/marigold" setup
      else say "Not added. You can do it later: marigold setup"; fi ;;
  esac

  if ! "$BIN/marigold" where | grep -q '"claude":"\|"agy":"'; then
    say ""
    say "No agent is here yet. One of the two is enough:"
    say "  Claude Code:  curl -fsSL https://claude.ai/install.sh | bash        then run  claude  once, to sign in"
    say "  Gemini:       curl -fsSL https://antigravity.google/cli/install.sh | bash   then run  agy  once, to sign in"
    say "Then run  marigold setup  so it says when it needs you."
  fi
  if [ -n "$("$BIN/marigold" ls 2>/dev/null | sed -n 2p)" ]; then
    say ""
    say "Sessions are running, and they go on with the service they were started with."
    say "When they are done:  marigold keeper restart   (closes them, starts the new one, opens them again)"
  fi
  case :$PATH: in *":$BIN:"*) ;; *) say ""; say "To type marigold in a terminal, open a new one, or add $BIN to your PATH." ;; esac
  say ""
  if [ "${OPEN:-no}" = yes ]; then
    say "Done. The Marigold that is open is still the one from before, and it can lose sight of your pins and colours:"
    say "close it and open it again from the Start menu. Your sessions go on."
  elif [ $WSL = yes ]; then say "Done. Open Marigold from the Start menu."; else say "Done."; fi
}

remove() {
  if [ -x "$BIN/marigold" ]; then
    if [ -n "$("$BIN/marigold" ls 2>/dev/null | sed -n 2p)" ]; then
      "$BIN/marigold" ls
      ask "These sessions end now (their conversations stay with Claude Code or Antigravity). Go on?" || stop "nothing was removed."
    fi
    # The hooks first: the agents would go on calling a program that is gone.
    "$BIN/marigold" setup --remove || stop "the hooks are still in the agents' settings, so nothing was removed. Take them out of ~/.claude/settings.json and ~/.gemini/config/hooks.json (\"marigold-status\"), then run this again."
    "$BIN/marigold" keeper stop >/dev/null 2>&1 || true
    rm -f "${BIN:?}/marigold" "${BIN:?}/marigold-keeper"
  fi
  if [ $WSL = yes ] && [ -d "${APP:?}" ]; then
    powershell 'Get-Process marigold -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "*\Programs\Marigold\*" } | Stop-Process; Start-Sleep -Milliseconds 500; Remove-Item -ErrorAction SilentlyContinue ([Environment]::GetFolderPath("Programs") + "\Marigold.lnk")' >/dev/null || true
    rm -f "${APP:?}/marigold.exe" "${APP:?}"/marigold.exe.old* "${APP:?}/WebView2Loader.dll" "${APP:?}/place.json"
    rmdir "${APP:?}" 2>/dev/null || true
    # What its web view kept: the size of the text, drafts, which hints were shown.
    rm -rf "${APP%/Programs/*}/io.github.lukefrost112.marigold"
  fi
  say "Marigold is gone, also what you had written and not sent. Left where they are:"
  say "  your conversations (they are Claude Code's or Antigravity's), ~/.claude/settings.json.before-marigold"
  say "  and ~/.gemini/config/hooks.json.before-marigold"
  say "  ~/.config/marigold (how the list was arranged) and ~/.local/state/marigold (the service's notes)"
  [ -d "$HOME/Pictures/clipboard" ] && say "  ~/Pictures/clipboard (pictures you pasted)"
  if grep -qs '"marigold"' "$HOME/.claude.json"; then say "If you gave Claude Code Marigold's tools:  claude mcp remove marigold"; fi
  return 0
}

main "$@"
