# The command

```sh
plainview [path[:line]] [options]
```

Without a path, it opens the current folder. Without `--wait` or `--detach`, it returns as soon as the window is open.

If you have [added the short name](getting-started.md#the-short-name), `pv` does the same. Scripts and agents should use `plainview`, which is always there.

## Options

| Option | Meaning |
| --- | --- |
| `--wait` | Wait until the person finishes, then print the result |
| `--detach` | Print the id of the request and return at once |
| `--focus <key>` | Go to a key in a `.env` file and edit its value |
| `--message <text>` | Show a short request above the file. Needs `--wait` or `--detach` |
| `--timeout <seconds>` | Stop waiting after this long. The request stays open |

## Requests

| Command | Meaning |
| --- | --- |
| `plainview status <id>` | Print how a request is going |
| `plainview wait <id>` | Wait for it, with `--timeout` if you like |
| `plainview cancel <id>` | Withdraw it. A window with unsaved changes stays open |

To open a file that is called `status`, `wait`, `cancel` or `update`, write `./status`.

## Update

`plainview update` installs the newest version. It stops if a request is open or something is not saved, so nothing is lost.

## Result

One line of JSON on standard output. Everything else goes to standard error.

| Field | Meaning |
| --- | --- |
| `version` | The version of this format, now `1` |
| `id` | The id of the request |
| `status` | `saved`, `unchanged`, `cancelled` or `pending` |
| `changed` | The keys that changed. Only for a single `.env` file |

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Saved, or the command did what you asked |
| 1 | Something went wrong |
| 2 | Incorrect usage |
| 10 | Finished without changes |
| 11 | Cancelled |
| 12 | Still open |
