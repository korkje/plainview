# Get started

plainview is in early development. It has only been tried on macOS, and there are no downloads yet, so for now you build it yourself.

## Build and install

You need [Rust](https://rustup.rs), [Node](https://nodejs.org) 22 or newer and [pnpm](https://pnpm.io).

```sh
git clone https://github.com/korkje/plainview
cd plainview
pnpm install
pnpm build
```

Move `target/release/bundle/macos/Plainview.app` to your Applications folder, and link the command:

```sh
sudo mkdir -p /usr/local/bin
sudo ln -s /Applications/Plainview.app/Contents/MacOS/plainview /usr/local/bin/plainview
```

> The `plainview` packages on npm and crates.io do not include the app. Until there is a release, build from source.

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
