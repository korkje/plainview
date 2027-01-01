import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { readdir, readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { promisify } from "node:util";
import { app, MOD, SECRET, setup, together } from "./app.mjs";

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
      for (let i = 0; i < 4; i++) assert.equal((await run(file, "--wait")).code, 10, `start ${i + 1}`);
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
    t.test("the command is installed with its short name, unless that is taken", { skip: process.platform !== "darwin" }, async (t) => {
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

// On its own, because keys only reach the window in front.
test("the title bar and the keys work with the system's", { skip: process.platform !== "darwin" }, async (t) => {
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
