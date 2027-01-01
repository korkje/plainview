#!/bin/sh
# Checks that an installed command finds its app, and that a request can be made.
set -eu
plainview=$1
file=$(mktemp -d)/.env
echo "A=1" > "$file"
"$plainview" --version
id=$("$plainview" "$file" --detach --focus A | sed 's/.*"id":"\([^"]*\)".*/\1/')
sleep 3
"$plainview" status "$id" && exit 1 || [ $? = 12 ]
"$plainview" cancel "$id"
"$plainview" status "$id" && exit 1 || [ $? = 11 ]
echo "The installed command works"
