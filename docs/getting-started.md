# Get started

plainview is in early development. It runs on macOS, Windows and Linux, but only macOS is used daily so far.

## Install

On macOS and Linux, run this in a terminal:

```sh
curl -fsSL https://plainview.ola.dev/install.sh | sh
```

On Windows, run this in PowerShell:

```powershell
irm https://plainview.ola.dev/install.ps1 | iex
```

Both also install the `plainview` command, and bring plainview up to date when you run them again. Linux needs apt, dnf or zypper, and asks for your password.

### With npm

```sh
npm install -g plainview
```

Or use it without installing, with `npx plainview`. Both bring the app itself. If plainview is already installed on your computer and is at least as new, that one opens instead. npm does not add the app to your Applications folder or Start menu. On Linux it needs WebKitGTK 4.1, which npm can't install.

### Or download it

[Download the newest version](https://github.com/korkje/plainview/releases/latest).

**macOS:** open the `.dmg` file and drag Plainview to your Applications folder. Open it and choose **Install Terminal Command**, which is also in the Plainview menu as **Install Command**. It needs macOS 14.5 or newer.

**Windows:** run the `.exe` file. It adds the `plainview` command too. It is not signed yet, so Windows may warn you about it: choose **More info** and then **Run anyway**.

**Linux:** install the `.deb` or `.rpm` file, which includes the command.

> The `plainview` package on crates.io holds only the command, not the app.

## The short name

`pv` can stand for `plainview`. On macOS you are asked when you install the command. On Windows and Linux, choose **Help → Add Short Command** in the app.

If another program is already called `pv`, such as Pipe Viewer, it keeps the name.

## Open something

```sh
plainview                 # this folder
plainview src/            # another folder
plainview src/app.ts:42   # a file, at a line
```

You can also drop files and folders on a plainview window, or use **File → Open Folder**.

## Build it yourself

You need [Rust](https://rustup.rs), [Node](https://nodejs.org) 22 or newer and [pnpm](https://pnpm.io). On Windows and Linux, also install [what Tauri needs](https://v2.tauri.app/start/prerequisites/).

```sh
git clone https://github.com/korkje/plainview
cd plainview
pnpm install
pnpm build    # puts an app or installer in target/release/bundle
```

## Next

- [Look at code](viewing.md): the tree, search, changes and keys
- [Let an agent ask you](agents.md): have an agent open a file and wait for you
