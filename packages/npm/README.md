# plainview

[plainview](https://plainview.ola.dev) is a small desktop app for looking at code, which agents can open for you.

```sh
npx plainview              # this folder
npx plainview src/app.ts   # a file
npx plainview .env --focus API_KEY --wait   # ask for a value, and wait for it
```

To have it in every terminal:

```sh
npm install -g plainview
```

`plainview update` brings it up to date.

This brings the app itself, for macOS 14.5 or newer, Windows (64-bit) and Linux (64-bit, with WebKitGTK 4.1). If plainview is already installed on your computer and is at least as new, that one opens instead.

npm does not add the app to your Applications folder or Start menu. For that, [download it](https://github.com/korkje/plainview/releases/latest). The [docs](https://plainview.ola.dev/docs/getting-started/) have the rest.
