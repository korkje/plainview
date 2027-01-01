# Look at code

Files open read-only, so you can click and press keys without changing anything.

## Find your way

Open a folder to see its tree. Files that Git ignores are dimmed, and left out of the finder and search. The exception is `.env` files, which the finder does include.

Use **Changed** above the tree to list only the files that differ from the last commit. Files you open from that list show their changes. In other changed files, use the **Changes** button.

Files reload by themselves when something else changes them, and keep their place.

## Change something

Press `e` to edit, and `⌘S` to save. Editing is meant for small fixes, so there is no autocomplete or formatting.

- Nothing is saved until you save it.
- Only what you changed is written. Line endings, permissions and links stay as they were.
- If the file changed on disk while you were editing, you see both versions and choose.

## Keys

| Key | Action |
| --- | --- |
| `⌘P` | Find a file |
| `⇧⌘F` | Search in the folder |
| `⌘F` | Find in the file |
| `⌘[` / `⌘]` | Back / forward |
| `e` / `Esc` | Start / stop editing |
| `⌘S` | Save |
| `⇧⌘C` | Copy `path:line`, ready to paste to an agent |
| `⌥Z` | Wrap long lines |
| `⌘+` / `⌘-` / `⌘0` | Text size |
| `⌘O` / `⇧⌘O` | Open a file / folder |
| `⌘W` | Close the window |

## Settings

There is no settings page. Plainview follows your system's light or dark theme, and remembers text size, line wrapping and the width of the sidebar.

## Limits

- Files over 50 MB, and binary files other than images, do not open.
- Files must be UTF-8 text.
- Very large files open without highlighting.
