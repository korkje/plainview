# plainview

Status: version 1 is built, 2027-01-02. What is described under later versions is not.

plainview is a small, open source, cross-platform desktop app for looking at code. Open anything instantly, read it comfortably, change a value when you need to. Agents can open it for you and find out what you did.

## Why

Most code is now written by agents, so many developers no longer need an IDE. They still need to read a file, check a change, or paste a secret into `.env`. Today that means a full editor or a viewer locked inside one agent tool.

## Principles

1. **Viewer first.** Files open read-only. Editing is a deliberate step.
2. **Editing text, not writing code.** Enough to fix a value, no more.
3. **Never lose or leak anything.** No silent overwrites, and no file contents in command output or logs.
4. **Any agent can drive it** with a shell command. No plugin required.
5. **Small and quick.** A feature that slows startup needs a very good reason.

## Not in scope, ever

- Autocomplete, linting, formatting, refactoring, multiple cursors
- Language servers, a terminal, debugging
- Built-in AI, accounts, telemetry
- A plugin system

A real editor does these better. Handing a file over to one is listed under Later.

## Look and feel

- The file is the main character. The app around it is quiet, and the same on every screen.
- A request is the exception: then the question comes first.
- On macOS it follows Apple's Human Interface Guidelines. Elsewhere it uses that system's shortcuts, fonts, title bar and button order.
- Every command is in the menu. The title bar only has what depends on the open file.
- Buttons beside each other are the same size. Colour marks the main one.

## Version 1

### Viewing

- Open a file or folder from the CLI, by drag and drop, or from the system file manager.
- File tree, syntax highlighting, line numbers, soft wrap toggle.
- Fuzzy file finder, find in file, search in folder.
- Live reload when a file changes on disk, keeping the scroll position.
- Copy selection, or copy a `path:line` reference.
- Text size, line wrapping and sidebar width are remembered. There are no other settings.
- Markdown and image previews. `e` goes straight from a preview to editing. Markdown previews do not run scripts or load remote content.
- Light and dark themes that follow the system.
- Ignored files are shown dimmed. Ignored folders, such as `node_modules`, start collapsed and are left out of search by default.
- Large files open without highlighting. Files over 50 MB and binary files other than images are refused with a clear message.
- A list of files changed since the last commit, and a toggle that shows the changes inside a file.
- Search in folder leaves out `.env` files, because its results would show their values.

### Editing

- `E` or the Edit button starts editing. `Esc` returns to viewing and keeps unsaved changes.
- Typing, undo and redo, find and replace, save. Nothing else.
- Saving is always explicit, and unsaved files are clearly marked.
- Files must be UTF-8, with or without a byte order mark. Saving preserves that, line endings, final newline, file permissions and symlinks. Changing one value produces a one-line diff.
- A failed save leaves the original file intact.
- If the file changed on disk while you had unsaved edits, show both versions and ask. Never pick one silently.
- Closing with unsaved changes asks first.

### `.env` files

- Applies to `.env` and `.env.*`.
- Values are masked until revealed, one at a time or all together.
- The value being edited is visible while it is being edited.
- Hidden values are not copied or previewed, and never fill in the search field.
- Unsaved contents are never written to recovery files or logs.
- Opening a `.env` file that does not exist starts an empty one. Saving creates it, readable only by the user.
- Commented-out assignments and lines that are not valid assignments are masked too, because either may hold a secret.

### CLI

```sh
plainview                         # open the current folder
plainview src/                    # open a folder
plainview src/app.ts:42           # open a file at a line
plainview .env --wait --focus STRIPE_KEY --message "Paste your Stripe test key"
```

| Option | Meaning |
| --- | --- |
| `--wait` | Block until the user finishes, then print a result |
| `--focus <key>` | Jump to a key in a `.env` file and start editing its value |
| `--message <text>` | Show a short plain-text request above the file |
| `--timeout <seconds>` | Stop waiting after this long; the request stays open |
| `--detach` | Print a request ID and return at once |

If the key given to `--focus` is missing, plainview adds an empty entry as an unsaved change. Without `--wait` or `--detach`, the command opens the window and returns.

Requests can be followed up by ID:

```sh
plainview status <id>                 # current state, returns at once
plainview wait <id> --timeout 60      # wait for a result
plainview cancel <id>                 # withdraw the request
```

### Short command

- The installed command is always `plainview`. Documentation and agent instructions use that name.
- `pv` is an optional shorthand. On macOS the app offers it when it installs the command, and elsewhere it is in the Help menu. It is not offered if another `pv` is on the `PATH`, because Pipe Viewer, a common Unix tool, uses the same name.
- Setup never replaces an existing `pv`.

### Updates

- Once a day the app asks GitHub for the newest version number, and sends nothing else. This can be turned off in the menu.
- A newer version shows as a quiet **Update** button, never while a request is open. Nothing is installed without asking.
- On macOS and Windows the app replaces itself, with a download that carries plainview's signature, and opens the same windows again. On Linux and with npm, it says what to run.
- `plainview update` does the same from a terminal. It refuses if a request is open or something is not saved.

### Request results

`--wait`, `--detach`, `status` and `wait` print one JSON object to stdout. Errors and diagnostics go to stderr.

```json
{"version": 1, "id": "k7f2", "status": "saved", "changed": ["STRIPE_KEY"]}
```

| Status | Meaning | Exit code |
| --- | --- | --- |
| `saved` | The user saved a change and finished | 0 |
| `unchanged` | The user finished without saving a change | 10 |
| `cancelled` | The user declined, or the request was withdrawn | 11 |
| `pending` | Still open, including after a timeout | 12, or 0 from `--detach` |

Exit code 1 means an error, and 2 means incorrect usage.

- A request bar shows the message with **Done** and **Cancel** buttons. With unsaved changes the button reads **Save and Finish**, and does that. Saving alone does not finish the request, so the user can save more than once.
- Closing the file or window counts as Done, after the unsaved-changes prompt.
- Cancel finishes the request but does not undo changes already saved.
- `changed` lists key names for `.env` files. It is omitted for other files.
- The result compares the file just before the user's first save with their last save, so other programs' changes are not reported as the user's.
- A cancelled request still lists `changed` keys if the user saved before cancelling.

### Security

- **Values never appear** in command output, logs or error messages. Key names may.
- **plainview does not hide secrets from the agent.** An agent with access to the file can read it after saving. The documentation must say so plainly.
- **Requests are untrusted.** Show the full resolved path, label the message as coming from a command, and render it as plain text.
- The CLI and app communicate through a local channel that only the current user can access. No network port is opened.

## Version 2

Before building review comments, try Diffity, difit and revdiff, which already offer diff review for agents. Only build them if those fall short.

- Changes compared with a branch or a supplied patch, not only the last commit.
- `plainview diff --wait`: the user comments on lines, and the agent receives the comments as JSON.
- Symbol outline.

## Later

- An "Open in…" command that hands the file to a real editor.
- Encodings other than UTF-8.
- Publish the viewer, tree and diff as a web component for other tools to embed.
- Open folders over SSH.

## Architecture

| Part | Responsibility |
| --- | --- |
| `packages/viewer` | TypeScript UI: viewer, tree and request bar. Takes content in and sends events out. No file or Tauri access. |
| `apps/desktop` | Tauri app: windows, files, watching, search and requests |
| `crates/cli` | The `plainview` command. Starts or contacts the app, then prints results. |

- **Tauri** for the desktop shell, to support macOS, Windows and Linux without bundling a browser.
- **CodeMirror 6** for viewing and editing. It uses the Lezer parser, not tree-sitter. Languages without a Lezer grammar use its simpler highlighting modes.
- One app process serves all windows, so later opens are quick.
- File access, saving and `.env` comparison live in Rust, where they can be tested without the UI.

The viewer boundary exists from the start, but the package stays private until the app is good.

## Targets

These are starting goals to measure against, not results.

| Measure | Target |
| --- | --- |
| Open a file, app already running | under 150 ms |
| Open a file, cold start | under 700 ms |
| Folder with 50,000 files | tree usable within 1 second |
| 10 MB text file | opens and scrolls smoothly |
| Installer size | under 20 MB |

## Build order

1. **The `.env` request.** Open a file, mask, edit, save safely, and return a result through `--wait`. Done when Claude Code can ask for a key and continue after the user saves it, on macOS.
2. **Everyday viewer.** Tree, highlighting, file finder, live reload, conflicts and `path:line`. Done when we have used it as our only viewer for two weeks.
3. **Complete version 1.** Search, previews, detached requests, and packages for all three platforms.
4. **Version 2,** starting with diff review.

After step 2, decide whether to continue. If the viewer built into the agent tool was enough, stop there or keep only the `.env` flow.

## Tests that matter most

- Changing one value leaves every other byte untouched, including with CRLF line endings, a BOM and no final newline.
- Permissions and symlinks survive a save.
- A failed or interrupted save leaves the original intact.
- A change on disk during editing always triggers the conflict prompt.
- Every request ends with the documented status and exit code, including when the app crashes (exit code 1).
- A known test secret never appears in stdout, stderr, logs or temporary files left behind.
- Two simultaneous requests, including for the same file, each get the right result.

## Open questions

1. Trademark and domain check for "plainview".
2. Whether Linux performance in Tauri's system webview is good enough. Test this during step 2.
3. Whether cancelling should offer to restore the file as it was when the request opened.
