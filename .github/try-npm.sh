#!/bin/bash
# Installs the npm packages in a folder, and checks that the command works and that
# the app it opens has the second argument in its path.
set -euo pipefail
packages=$(cd "$1" && pwd) here=$(cd "$(dirname "$0")" && pwd)
cd "$(mktemp -d)"
npm init -y > /dev/null
npm install --no-audit --no-fund "$packages"/*.tgz
"$here/try.sh" node_modules/.bin/plainview
case $(uname -s) in
  MINGW* | MSYS*) running=$(ps -W | grep '[p]lainview-app') ;;
  *) running=$(ps ax -o command | grep '[p]lainview-app --background') ;;
esac
echo "$running"
grep -q "$2" <<< "$running"
case $(uname -s) in
  MINGW* | MSYS*) taskkill //F //IM plainview-app.exe ;;
  *) pkill -x plainview-app ;;
esac
