#!/bin/bash
# Checks that an installed app replaces itself with a newer one:
#   .github/try-update.sh prepare <folder>           makes a key, and settings for an older app that trusts it
#   .github/try-update.sh run <folder> <system> <update> <plainview>
# The older app is the same one, but calls itself 0.0.1 and looks on this computer.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
folder=$(cd "$2" && pwd)
port=8319
if [ "$1" = prepare ]; then
  (cd "$here/../apps/desktop" && pnpm exec tauri signer generate --ci -p "" -w "$folder/key" > /dev/null)
  cat > "$folder/older.json" <<JSON
{ "version": "0.0.1", "plugins": { "updater": {
  "pubkey": "$(cat "$folder/key.pub")",
  "endpoints": ["http://127.0.0.1:$port/latest.json"],
  "dangerousInsecureTransportProtocol": true } } }
JSON
  exit
fi
system=$3 update=$4 plainview=$5
version=$("$plainview" --version | tr -d '\r' | sed 's/plainview //')
cp "$update" "$folder/"
(cd "$folder" && TAURI_SIGNING_PRIVATE_KEY=$(cat key) node "$here/updates.mjs" "$version" "http://127.0.0.1:$port" latest.json "$system=$(basename "$update")")
python=$(command -v python3 || command -v python)
"$python" -m http.server $port --bind 127.0.0.1 --directory "$folder" > "$folder/server.log" 2>&1 &
trap 'kill %1' EXIT
file=$folder/open.txt
echo hello > "$file"

# A request must not be interrupted.
id=$("$plainview" "$file" --detach | sed 's/.*"id":"\([^"]*\)".*/\1/')
sleep 3
if "$plainview" update; then echo "It did not wait for the request"; exit 1; fi
"$plainview" cancel "$id"
"$plainview" "$file"
sleep 3
"$plainview" update
cat "$folder/server.log"
