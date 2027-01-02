# plainview

A small desktop app for looking at code. [Website and docs](https://plainview.ola.dev)

Open a file, read it, change a value when you need to. Agents can open it for you and find out what you did.

**Early days.** It runs on macOS, Windows and Linux, but only macOS is used daily so far. [SPEC.md](SPEC.md) describes where this is going.

## Install

On macOS and Linux:

```sh
curl -fsSL https://pv.ola.dev/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://pv.ola.dev/install.ps1 | iex
```

With npm, on all systems: `npm install -g plainview`, or `npx plainview` to just try it.

Or [download it](https://github.com/korkje/plainview/releases/latest) for macOS, Windows or Linux. [Get started](https://plainview.ola.dev/docs/getting-started/) has the details for each system.

## Look at code

```sh
plainview                 # this folder
plainview src/app.ts:42   # a file, at a line
```

- A file tree, a fuzzy file finder, and search in the whole folder
- Highlighting for the languages you are likely to meet, and rendered Markdown
- Files reload by themselves when something else changes them
- A list of what changed since the last commit, with the changes shown in the file
- Files are read-only until you press `E`

There is nothing to set up. It follows your system's theme and the project's `.gitignore`, and remembers text size, line wrapping and sidebar width.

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

`E` edits and `Esc` stops. Find a file with `⌘P` or `Ctrl+P`, and search the folder with `⇧⌘F` or `Ctrl+Shift+F`. Everything else is in the menu and in [the docs](https://plainview.ola.dev/docs/viewing/).

## Build

You need Rust, Node and pnpm.

```sh
pnpm install
pnpm build    # makes an app or installer in target/release/bundle
```

## Test

```sh
cargo test && pnpm check && pnpm test
pnpm e2e:build && pnpm e2e    # on macOS, out of sight
pnpm speed                    # measures a release build
```

## License

MIT
