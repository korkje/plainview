# Look at code

Files open read-only, so you can click and press keys without changing anything.

## Find your way

Open a folder to see its tree. Files that Git ignores are dimmed, and left out of the finder and search. The exception is `.env` files, which the finder does include.

Use **Changed** above the tree to list only the files that differ from the last commit. Files you open from that list show their changes. In other changed files, use the **Changes** button.

Files reload by themselves when something else changes them, and keep their place.

## Change something

Press `E` to edit, and save when you are done. Editing is meant for small fixes, so there is no autocomplete or formatting.

- Nothing is saved until you save it.
- Only what you changed is written. Line endings, permissions and links stay as they were.
- If the file changed on disk while you were editing, you see both versions and choose.

Lines too long for the window can be wrapped with the **Wrap** button, which shows up when there are any.

## Keys

| macOS | Windows and Linux | Action |
| --- | --- | --- |
| `⌘P` | `Ctrl+P` | Find a file |
| `⇧⌘F` | `Ctrl+Shift+F` | Search in the folder |
| `⌘F` | `Ctrl+F` | Find in the file |
| `⌘[` / `⌘]` | `Alt+←` / `Alt+→` | Back / forward |
| `E` / `Esc` | `E` / `Esc` | Start / stop editing |
| `⌘S` | `Ctrl+S` | Save |
| `⌘↩` | `Ctrl+Enter` | Save and finish a request |
| `⇧⌘C` | `Ctrl+Shift+C` | Copy `path:line`, ready to paste to an agent |
| `⌥Z` | `Alt+Z` | Wrap long lines |
| `⌃⌘S` | `Ctrl+B` | Hide or show the sidebar |
| `⌘+` / `⌘-` / `⌘0` | `Ctrl` with `+` / `-` / `0` | Text size |
| `⌘O` / `⇧⌘O` | `Ctrl+O` / `Ctrl+Shift+O` | Open a file / folder |
| `⌘W` | `Ctrl+W` | Close the window |

Everything is also in the menu: the menu bar on macOS, and the **•••** button elsewhere.

## Settings

There is no settings page. plainview follows your system's light or dark theme, and remembers text size, line wrapping and the width of the sidebar.

## Limits

- Files over 50 MB, and binary files other than images, do not open.
- Files must be UTF-8 text.
- Very large files open without highlighting.
