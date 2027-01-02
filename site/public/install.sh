#!/bin/sh
# Installs plainview, or brings it up to date, on macOS and Linux:
#   curl -fsSL https://plainview.ola.dev/install.sh | sh
# On macOS it puts the app in Applications and its command on the PATH.
# On Linux it installs the .deb or .rpm package, which asks for your password.
set -eu

# Everything is in functions, so that nothing runs if only half of this arrives.
say() { printf '%s\n' "$*"; }
fail() { printf 'plainview: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" > /dev/null 2>&1; }

as_root() {
  if [ "$(id -u)" = 0 ]; then "$@"
  elif has sudo; then sudo "$@"
  else fail "this needs to run as root: $*"
  fi
}

download() {
  say "Downloading $1"
  curl -fL --progress-bar --proto '=https' -o "$work/$1" "$repo/releases/download/v$version/$1" || fail "the download did not work"
}

mac() {
  minimum=14.5
  [ "$(printf '%s\n' "$minimum" "$(sw_vers -productVersion)" | sort -V | head -1)" = "$minimum" ] || fail "this needs macOS $minimum or newer"
  folder=/Applications
  [ -w "$folder" ] || { folder=$HOME/Applications; mkdir -p "$folder"; }
  app=$folder/Plainview.app
  # It may have unsaved changes, so closing it is up to you.
  if pgrep -f "^$app/Contents/MacOS/plainview-app" > /dev/null; then fail "quit plainview first, and then run this again"; fi

  image=Plainview_$version.dmg
  download "$image"
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/image" "$work/$image"
  # Only an app that was signed by plainview's developer and checked by Apple.
  codesign --verify --deep --strict -R '=anchor apple generic and certificate leaf[subject.OU] = "J8Q5E277P4" and notarized' "$work/image/Plainview.app" \
    || fail "the app is not signed as it should be, so it was not installed"
  rm -rf "$folder/.Plainview.new"
  ditto "$work/image/Plainview.app" "$folder/.Plainview.new"
  rm -rf "$app"
  mv "$folder/.Plainview.new" "$app"
  say "Installed plainview $version in $folder"
  link "$app/Contents/MacOS/plainview"
}

# Puts the command in the first folder on the PATH that is meant for it and can be changed.
link() {
  target=
  for bin in /usr/local/bin /opt/homebrew/bin "$HOME/.local/bin" "$HOME/bin"; do
    case ":$PATH:" in *":$bin:"*) ;; *) continue ;; esac
    if [ -d "$bin" ] && [ -w "$bin" ]; then target=$bin; break; fi
  done
  missing=
  for name in plainview pv; do
    found=$(command -v "$name" || true)
    # An installed one, or another program with the same name.
    [ -z "$found" ] || continue
    if [ -n "$target" ] && { [ -L "$target/$name" ] || [ ! -e "$target/$name" ]; }; then
      ln -sf "$1" "$target/$name"
    else
      missing=yes
    fi
  done
  if [ -n "$missing" ]; then
    say "To use it in the terminal, open Plainview and choose Install Command in the Plainview menu."
  else
    start
  fi
}

linux() {
  [ "$(uname -m)" = x86_64 ] || fail "there is no version for $(uname -m) yet"
  if has apt-get; then
    package=Plainview_${version}_amd64.deb
    download "$package"
    # So that apt's own user can read it.
    chmod 755 "$work"
    as_root apt-get install -y "$work/$package"
  elif has dnf; then
    package=Plainview-$version-1.x86_64.rpm
    download "$package"
    as_root dnf install -y "$work/$package"
  elif has zypper; then
    package=Plainview-$version-1.x86_64.rpm
    download "$package"
    as_root zypper --non-interactive install --allow-unsigned-rpm "$work/$package"
  else
    fail "this needs apt, dnf or zypper. Build it instead: https://plainview.ola.dev/docs/getting-started/"
  fi
  say "Installed plainview $version"
  start
}

start() {
  say "Type plainview in a terminal to look at the folder you are in."
}

main() {
  has curl || fail "this needs curl"
  repo=https://github.com/korkje/plainview
  # The address of the latest release ends with its version.
  latest=$(curl -fsSL --proto '=https' -o /dev/null -w '%{url_effective}' "$repo/releases/latest") || fail "cannot reach GitHub"
  version=${latest##*/v}
  case $version in [0-9]*.[0-9]*.[0-9]*) ;; *) fail "cannot find the latest version" ;; esac
  work=$(mktemp -d)
  trap 'if [ -d "$work/image" ]; then hdiutil detach -quiet "$work/image" || true; fi; rm -rf "$work"' EXIT
  trap 'exit 1' INT TERM HUP
  case $(uname -s) in
    Darwin) mac ;;
    Linux) linux ;;
    *) fail "this is for macOS and Linux. For Windows, see https://plainview.ola.dev/docs/getting-started/" ;;
  esac
}

main
