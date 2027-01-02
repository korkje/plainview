# Security and privacy

- **Nothing leaves your machine.** plainview has no account and no telemetry. The only thing it does on the network is to look for a newer version, as described below. Web links in Markdown open in your browser when you click them, and remote images do not load.
- **Values stay out of output.** The command, its errors and its results never contain what is in a file.
- **An agent can still read the file.** plainview keeps a secret out of the conversation. It cannot keep it from a program that has access to the file.
- **Requests may come from anything that can run a command.** The window labels the message as coming from a command, and names the whole path of the file or folder it is about. Check both before you paste a secret.
- **Only you can reach the app.** The command talks to it through a local channel that only your user can open, and nothing listens on the network.
- **Hidden values are only hidden on screen.** They protect against someone looking over your shoulder or a shared screen. Copying a hidden value copies dots, so show it first if you need it.
- **Folders can come from anyone.** plainview uses Git to find changes, but does not run programs that a project's own Git settings name. A link that leads out of the folder shows where it goes.

## Updates

Once a day, plainview asks GitHub for the number of the newest version. Like any website you visit, GitHub sees your IP address. plainview sends nothing about you, your computer or your files. Turn it off with **Check for Updates Daily** in the menu.

Nothing is installed until you ask for it. An update that the app installs itself, on macOS and Windows, must be signed with plainview's own key, and the signature says which version it is. Anything else is refused.

Found a problem? [Report it privately on GitHub](https://github.com/korkje/plainview/security/advisories/new).
