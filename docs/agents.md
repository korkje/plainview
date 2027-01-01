# Let an agent ask you

Any agent that can run a command can open a file for you, wait, and find out what you did. There is no plugin to install.

## Ask for a secret

```sh
plainview .env --wait --focus STRIPE_KEY --message "Paste your Stripe test key"
```

A window opens with the message on top and the cursor on that value. All other values are hidden. If the key or the file does not exist, it is added when you save.

Paste the value and choose **Save and Finish**. The command then prints:

```json
{"version":1,"id":"3f9a1c07","status":"saved","changed":["STRIPE_KEY"]}
```

It names the keys that changed, never their values.

> This keeps the secret out of the chat and its logs. It does not hide it from the agent: anything that can read the file can still read the secret.

## Ask for a look

Without `--focus`, this works for any file or folder:

```sh
plainview src/ --wait --message "Is this what you had in mind?"
```

## Tell your agent about it

Add something like this to your `AGENTS.md` or `CLAUDE.md`:

```md
When you need a secret from me, never ask for it in the chat. Run
`plainview .env --wait --focus KEY_NAME --message "What you need and why"`
and continue when it exits with code 0. Do not read the value back.
```

## When commands time out

Many agents stop commands that run for more than a few minutes. Let the command return at once, and ask again later:

```sh
plainview .env --detach --focus STRIPE_KEY    # prints an id
plainview wait 3f9a1c07 --timeout 60          # waits up to a minute
```

Results are kept until the app quits. See [the command](cli.md) for every option and exit code.
