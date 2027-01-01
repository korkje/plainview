# Plainview

A small desktop app for looking at code. Open a file, read it, change a value when you need to. Agents can open it for you and find out what you did.

**Early days.** Only macOS works so far, there are no downloads yet, and only single files open. [SPEC.md](SPEC.md) describes where this is going.

## Ask a person for a secret

```sh
plainview .env --wait --focus STRIPE_KEY --message "Paste your Stripe test key"
```

A window opens with the cursor on that value and every other value hidden. When the person is done, the command prints what happened:

```json
{"version":1,"id":"3f9a1c07","status":"saved","changed":["STRIPE_KEY"]}
```

The output names the keys that changed, never their values. This keeps secrets out of chats and logs, but **it does not hide them from the agent**: anything that can read the file can still read the secret.

| Exit code | Meaning |
| --- | --- |
| 0 | Saved |
| 10 | Finished without changes |
| 11 | Cancelled |
| 12 | Still open |
| 1, 2 | Error, incorrect usage |

If your agent's commands time out, use `--detach` to get an ID, then `plainview wait <id> --timeout 60`. See `plainview --help` for the rest.

## Keys

| Key | Action |
| --- | --- |
| `e` / `Esc` | Start / stop editing |
| `⌘S` | Save |
| `⌘F` | Find |
| `⌘W` | Close, which also finishes the request |

## Build

You need Rust, Node and pnpm.

```sh
pnpm install
pnpm build    # makes target/release/bundle/macos/Plainview.app
ln -s /Applications/Plainview.app/Contents/MacOS/plainview /usr/local/bin/plainview
```

Move the app to `/Applications` before making the link.

## Test

```sh
cargo test && pnpm check && pnpm test
pnpm e2e:build && pnpm e2e    # opens real windows
```

## License

MIT
