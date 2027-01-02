import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { connect } from "node:net";
import { join } from "node:path";
import { test } from "node:test";
import { promisify } from "node:util";
import { app, inFront, MOD, SECRET, setup, together } from "./app.mjs";

const options = { concurrency: together, timeout: 120_000 };
test("requests", options, async (t) => {
  await Promise.all([
    t.test("a pasted value is saved and reported by name only", async (t) => {
      const { dir, file, run, read } = await setup(t, `
        if (document.body.textContent.includes("hidden")) return; // not masked
        if ($("#message").textContent !== "Paste <b>it</b>") return;
        await type("${SECRET}"); key("s", { ${MOD}: true });
        await until(() => $("#state").textContent === "");
        $("#done").click();`, "A=hidden\r\nB=old # note\r\n");
      const { code, result } = await run(file, "--wait", "--focus", "B", "--message", "Paste <b>it</b>");
      assert.equal(code, 0);
      assert.deepEqual(result, { version: 1, id: result.id, status: "saved", changed: ["B"] });
      assert.equal(await read(), `A=hidden\r\nB=${SECRET} # note\r\n`);
      assert.deepEqual((await readdir(dir)).sort(), [".env", "page.js", "run"]);
      assert.equal((await run("status", result.id)).code, 0, "the result outlives the window");
    }),
    t.test("a missing file and key are added", async (t) => {
      const { file, run, read } = await setup(t, `await type("x"); if ($("#done").textContent === "Save and Finish") $("#done").click();`, null);
      const { code, result } = await run(file, "--wait", "--focus", "KEY");
      assert.equal(code, 0);
      assert.deepEqual(result.changed, ["KEY"]);
      assert.equal(await read(), "KEY=x\n");
    }),
    t.test("finishing without typing changes nothing", async (t) => {
      const { file, run, read } = await setup(t, `$("#done").click();`);
      const before = await read();
      assert.equal((await run(file, "--wait", "--focus", "NEW")).code, 10);
      assert.equal(await read(), before);
    }),
    t.test("line numbers sit beside their lines", async (t) => {
      const { file, run } = await setup(t, `
        await sleep(300);
        const lines = [...document.querySelectorAll(".cm-line")];
        const numbers = [...document.querySelectorAll(".cm-lineNumbers .cm-gutterElement")].filter((e) => e.offsetHeight);
        const top = (e) => e.getBoundingClientRect().top;
        if (lines.length > 2 && lines.every((line, i) => Math.abs(top(line) - top(numbers[i])) < 2)) $("#done").click();
        else $("#cancel").click();`);
      assert.equal((await run(file, "--wait")).code, 10);
    }),
    t.test("quitting asks about unsaved changes, also from the Dock", async (t) => {
      const { file, run, read } = await setup(t, `
        await type("mine"); window.__TAURI_INTERNALS__.invoke("terminate");
        (await button("Save")).click();`);
      assert.equal((await run(file, "--wait", "--focus", "A")).code, 0);
      assert.equal(await read(), "A=mine\r\nB=secret2 # note\r\n");
    }),
    t.test("quitting with nothing unsaved ends the request", async (t) => {
      const { file, run } = await setup(t, `window.__TAURI_INTERNALS__.invoke("terminate");`);
      assert.equal((await run(file, "--wait")).code, 10);
    }),
    t.test("quitting and starting again at once works every time", async (t) => {
      const { file, run } = await setup(t, `window.__TAURI_INTERNALS__.invoke("terminate");`);
      for (let i = 0; i < 4; i++) {
        const { code, stderr } = await run(file, "--wait");
        assert.equal(code, 10, `start ${i + 1}: ${stderr}`);
      }
    }),
    // On macOS the system draws them.
    t.test("the window's own close button asks about unsaved changes", { skip: process.platform === "darwin" }, async (t) => {
      const { file, run, read } = await setup(t, `
        await type("mine"); (await until(() => $("header .window-buttons .close"))).click();
        (await button("Save")).click();`);
      assert.equal((await run(file, "--wait", "--focus", "A")).code, 0);
      assert.equal(await read(), "A=mine\r\nB=secret2 # note\r\n");
    }),
    t.test("unsaved changes keep Windows from logging off", { skip: process.platform !== "win32" }, async (t) => {
      const { file, run } = await setup(t, `
        const may = () => window.__TAURI_INTERNALS__.invoke("may_log_out");
        const before = await may();
        await type("mine"); const unsaved = await may();
        key("s", { ctrlKey: true }); await until(() => $("#state").textContent === "");
        await sleep(100);
        if (before && !unsaved && await may()) $("#done").click(); else $("#cancel").click();`);
      assert.equal((await run(file, "--wait", "--focus", "A")).code, 0);
    }),
    t.test("Windows knows the maximize button", { skip: process.platform !== "win32" }, async (t) => {
      const { file, run } = await setup(t, `
        const click = () => window.__TAURI_INTERNALS__.invoke("click_maximize");
        const maximized = () => "maximized" in document.documentElement.dataset;
        const { x, y, width, height } = $(".window-buttons .maximize").getBoundingClientRect();
        const place = [x, y, width, height].map((n) => Math.round(n * devicePixelRatio));
        await window.__TAURI_INTERNALS__.invoke("maximize_button", { place }).catch((error) => note("no cover: " + error));
        const known = await click(); await note("known: " + known); await until(maximized);
        await sleep(300);
        const again = await click(); await until(() => !maximized());
        if (known && again) $("#done").click(); else $("#cancel").click();`);
      assert.equal((await run(file, "--wait")).code, 10);
    }),
    // macOS does this itself, through events that a test cannot send.
    t.test("starting the app again opens the file in the running app", { skip: process.platform === "darwin" }, async (t) => {
      const { dir, file, run, env } = await setup(t, `
        if ($("#path").textContent.endsWith("other.env")) {
          $("#edit").click(); await until(() => document.activeElement.isContentEditable);
          await type("opened"); key("s", { ${MOD}: true });
        }`);
      const other = join(dir, "other.env");
      await writeFile(other, "");
      assert.equal((await run(file, "--detach")).code, 0);
      await promisify(execFile)(app, [other], { env, timeout: 10_000 });
      while (!(await readFile(other, "utf8")).includes("opened")) await new Promise((r) => setTimeout(r, 100));
    }),
    t.test("starting the app without a file asks what to open", async (t) => {
      const { env, noted } = await setup(t, `
        await until(() => [...document.querySelectorAll("main .pv-buttons button")].map((b) => b.textContent).join() === "Open Folder…,Open File…");`);
      const child = spawn(app, [], { env, stdio: "ignore" });
      t.after(() => child.kill());
      await noted("finished");
    }),
    ...[true, ...(process.platform === "darwin" ? [false] : [])].map((drop) =>
      t.test(`files ${drop ? "dropped on a window" : "opened from the Finder"} get their own windows`, async (t) => {
        const { dir, file, run, noted } = await setup(t, `
          const name = $("#path b").textContent;
          await note("shows " + name);
          if (name === ".env") {
            const folder = $("#path").title.slice(0, -4);
            window.__TAURI_INTERNALS__.invoke("hand_over", { paths: [folder + "one æ.txt", folder + "two.txt"], drop: ${drop} });
          }`);
        await writeFile(join(dir, "one æ.txt"), "1");
        await writeFile(join(dir, "two.txt"), "2");
        await run(file);
        await Promise.all(["one æ.txt", "two.txt"].map((name) => noted(`shows ${name}`)));
      })),
    t.test("the command is installed with its short name, unless that is taken", { skip: inFront }, async (t) => {
      const { dir, env, noted } = await setup(t, `
        const invoke = window.__TAURI_INTERNALS__.invoke;
        const sheet = async (text, press) => {
          for (;; await sleep(50)) {
            const found = await invoke("sheet");
            if (!found.join("\\n").includes(text)) continue;
            if (press) await invoke("sheet", { press });
            return found;
          }
        };
        const gone = async () => { while ((await invoke("sheet")).length) await sleep(50); };
        const install = await until(() => $(".quiet:not([hidden])"));
        install.click(); await sheet("pv for short", "Cancel"); await gone();
        if (install.hidden) return;
        install.click(); await sheet("pv for short", "Install with pv");
        await sheet("Type pv", "OK"); await gone();
        await until(() => install.hidden);
        void invoke("install_command"); await sheet("Already installed", "OK"); await gone();
        await note("installed");
        await sleep(1000);
        void invoke("install_command"); await sheet("belongs to another program", "OK");
        await note("all good");`);
      const bin = join(dir, "the bin");
      const child = spawn(app, [], { env: { ...env, PLAINVIEW_E2E_BIN: bin }, stdio: "ignore" });
      t.after(() => child.kill());
      await noted("installed");
      const { stdout } = await promisify(execFile)(join(bin, "pv"), ["--version"]);
      assert.match(stdout, /^plainview /);
      await rm(join(bin, "pv"));
      await writeFile(join(bin, "pv"), "theirs");
      await noted("all good");
    }),
    t.test("cancelling", async (t) => {
      const { file, run } = await setup(t, `$("#cancel").click();`);
      assert.equal((await run(file, "--wait")).code, 11);
    }),
    t.test("a timeout leaves the request open until it is withdrawn", async (t) => {
      const { file, run } = await setup(t, "");
      const { code, result } = await run(file, "--wait", "--timeout", "1");
      assert.equal(code, 12);
      assert.equal((await run("cancel", result.id)).code, 0);
      assert.equal((await run("wait", result.id)).code, 11);
    }),
    t.test("withdrawing still tells what was saved", async (t) => {
      const { file, run, read } = await setup(t, `await type("x"); key("s", { ${MOD}: true });`);
      const { result } = await run(file, "--detach", "--focus", "A");
      while (!(await read()).startsWith("A=x")) await new Promise((r) => setTimeout(r, 100));
      await run("cancel", result.id);
      assert.deepEqual((await run("wait", result.id)).result.changed, ["A"]);
    }),
    t.test("a change on disk while editing asks first", async (t) => {
      const { file, run, read, noted } = await setup(t, `
        await type("mine"); await note("typed");
        (await button("Save Yours")).click();
        await until(() => $("#state").textContent === ""); $("#done").click();`);
      const waiting = run(file, "--wait", "--focus", "A");
      await noted("typed");
      await writeFile(file, "A=agent\nB=2\n");
      assert.equal((await waiting).code, 0);
      assert.equal(await read(), "A=mine\r\nB=secret2 # note\r\n");
    }),
    t.test("an unedited file reloads", async (t) => {
      const { file, run, noted } = await setup(t, `
        $("#reveal").click();
        await until(() => document.body.textContent.includes("fresh")); $("#done").click();`);
      const waiting = run(file, "--wait");
      await noted();
      await writeFile(file, "A=fresh\n");
      assert.equal((await waiting).code, 10);
    }),
  ]);
});

/** Says that `version` is the newest one. Its download is not signed by plainview. */
async function updates(t, { env }, version, updater) {
  const asked = [];
  const server = createServer((request, response) => {
    asked.push(request.url);
    const release = { signature: "bm90aGluZw==", url: `http://127.0.0.1:${server.address().port}/download` };
    const systems = ["darwin-aarch64", "darwin-x86_64", "linux-x86_64", "linux-aarch64", "windows-x86_64"];
    response.end(request.url === "/download" ? "not plainview" : JSON.stringify({ version, platforms: Object.fromEntries(systems.map((s) => [s, release])) }));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  t.after(() => server.close());
  env.PLAINVIEW_E2E_UPDATES = `http://127.0.0.1:${server.address().port}/latest.json`;
  env.PLAINVIEW_E2E_UPDATER = updater;
  return asked;
}

test("updates", options, async (t) => {
  await Promise.all([
    t.test("where the system installs plainview, the button says what to run", async (t) => {
      const it = await setup(t, `
        (await until(() => !$("#update").hidden && $("#update"))).click();
        await note("run " + (await until(() => $("dialog code"))).textContent);`);
      await updates(t, it, "99.0.0", "script");
      await it.run(it.file);
      await it.noted("run curl -fsSL");
    }),
    t.test("a download that plainview did not sign is refused", async (t) => {
      const it = await setup(t, `
        (await until(() => !$("#update").hidden && $("#update"))).click();
        await until(() => !$("#notice").hidden && !$("#update").disabled);
        await note("refused: " + $("#notice").textContent);`);
      const asked = await updates(t, it, "99.0.0", "app");
      await it.run(it.file);
      await it.noted("refused: Could not get plainview 99.0.0");
      assert.ok(asked.includes("/download"));
      assert.equal((await it.run("status", "none")).stderr.trim(), "plainview: There is no request none", "the app is still there");
    }),
    t.test("the command waits for a request, which shows no button", async (t) => {
      const it = await setup(t, `await sleep(1500); if ($("#update").hidden) await note("hidden");`);
      await updates(t, it, "99.0.0", "app");
      await it.run(it.file, "--detach");
      await it.noted("hidden");
      const { code, stderr } = await it.run("update");
      assert.equal(code, 1);
      assert.match(stderr, /a request is still open/);
    }),
    t.test("the command says when there is nothing newer", async (t) => {
      const it = await setup(t, "");
      await updates(t, it, "0.0.1", "app");
      const { code, stdout } = await it.run("update");
      assert.deepEqual([code, stdout.trim()], [0, "plainview is up to date"]);
    }),
    t.test("it looks once a day, and not at all when that is off", async (t) => {
      const now = Math.floor(Date.now() / 1000);
      for (const [known, looks] of [[{ looked: now - 60 }, 0], [{ off: true }, 0], [{ looked: now - 90_000 }, 1]]) {
        const it = await setup(t, `await sleep(1500); await note("waited");`);
        const asked = await updates(t, it, "0.0.1", "app");
        await mkdir(join(it.dir, "run"));
        await writeFile(join(it.dir, "run", "updates.json"), JSON.stringify(known));
        await it.run(it.file);
        await it.noted("waited");
        assert.equal(asked.length, looks, JSON.stringify(known));
      }
    }),
    // Node cannot reach the app's channel on Windows.
    t.test("restarting opens the same file again", { skip: process.platform === "win32" }, async (t) => {
      const it = await setup(t, `await note("showing " + $("#path b").textContent);`);
      await it.run(it.file);
      await it.noted("showing .env");
      const pid = await readFile(join(it.dir, "run", "app.pid"), "utf8");
      const reply = await new Promise((done) => {
        const socket = connect(join(it.dir, "run", "app.sock"), () => socket.write('{"command":"restart"}\n'));
        socket.on("data", (data) => done(JSON.parse(data)));
      });
      assert.equal(reply.reply, "opened");
      const shown = async () => (await readFile(join(it.dir, "run", "notes.txt"), "utf8")).split("showing .env").length - 1;
      for (const end = Date.now() + 20_000; (await shown()) < 2; await new Promise((r) => setTimeout(r, 100))) {
        assert.ok(Date.now() < end, "the file did not come back");
      }
      assert.notEqual(await readFile(join(it.dir, "run", "app.pid"), "utf8"), pid);
    }),
  ]);
});

// On its own, because keys only reach the window in front.
test("the title bar and the keys work with the system's", { skip: inFront }, async (t) => {
  const { file, run, read } = await setup(t, `
    const size = () => parseInt(getComputedStyle(document.documentElement).getPropertyValue("--code-size"));
    const { invoke } = window.__TAURI_INTERNALS__;
    const before = size();
    await invoke("press", { key: "=" }); await sleep(700);
    const grown = size() - before;
    for (let i = 0; i < grown; i++) key("-", { metaKey: true }); // The size is remembered, also between tests.
    const box = $("#edit").getBoundingClientRect();
    const apart = (await invoke("window_buttons")).over[0] - (box.top + box.bottom) / 2;
    await invoke("save", { text: JSON.stringify({ grown, apart }), overwrite: null });
    $("#done").click();`);
  await run(file, "--wait");
  // One step means that the menu did not also act on a key that the page handled.
  // The page's buttons are on the same line as the system's.
  assert.deepEqual(JSON.parse(await read()), { grown: 1, apart: 0 });
});
