# Get started

plainview is in early development. It runs on macOS, Windows and Linux, but only macOS is used daily so far. There are no downloads yet, so for now you build it yourself.

## Build and install

You need [Rust](https://rustup.rs), [Node](https://nodejs.org) 22 or newer and [pnpm](https://pnpm.io). On Windows and Linux, also install [what Tauri needs](https://v2.tauri.app/start/prerequisites/).

```sh
git clone https://github.com/korkje/plainview
cd plainview
pnpm install
pnpm build
```

**macOS:** move `target/release/bundle/macos/Plainview.app` to your Applications folder and open it. Then choose **Install Terminal Command**, which is also in the Plainview menu as **Install Command**.

**Windows:** run the installer in `target\release\bundle\nsis`. It adds the `plainview` command too.

**Linux:** install the package in `target/release/bundle/deb` or `target/release/bundle/rpm`, which includes the command.

> The `plainview` packages on npm and crates.io do not include the app. Until there is a release, build from source.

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

## Next

- [Look at code](viewing.md): the tree, search, changes and keys
- [Let an agent ask you](agents.md): have an agent open a file and wait for you
