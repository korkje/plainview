// Drives the real app through the real command. Needs the app built with the
// `e2e` feature: see `pnpm e2e` in package.json.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { test } from "node:test";

const bin = resolve("target/debug/plainview");
const SECRET = "sk_test_do_not_leak";

/** Runs in the page, before `script`. */
const helpers = `
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (find) => { for (;;) { const found = find(); if (found) return found; await sleep(20); } };
  const $ = (selector) => document.querySelector(selector);
  const button = (label) => until(() => [...document.querySelectorAll("dialog button")].find((b) => b.textContent === label));
  const loaded = () => until(() => document.documentElement?.dataset.ready === "");
  // The editor reads typed text just after the browser inserts it.
  const type = async (text) => { document.execCommand("insertText", false, text); await sleep(50); };
  const key = (key, more = {}) => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...more }));
`;

async function setup(t, script, contents = "A=1\r\nB=secret2 # note\r\n") {
  const dir = await mkdtemp(join(tmpdir(), "plainview-e2e-"));
  const file = join(dir, ".env");
  const page = join(dir, "page.js");
  const runtime = join(dir, "run");
  if (contents !== null) await writeFile(file, contents);
  await writeFile(page, `(async () => { if (window.top !== window) return; ${helpers} await loaded(); ${script} })();`);
  const env = { ...process.env, PLAINVIEW_RUNTIME_DIR: runtime, PLAINVIEW_E2E_SCRIPT: page };
  const run = (...args) =>
    new Promise((done) => {
      const child = spawn(bin, args, { env, timeout: 10_000 });
      const out = { stdout: "", stderr: "" };
      child.stdout.on("data", (d) => (out.stdout += d));
      child.stderr.on("data", (d) => (out.stderr += d));
      child.on("close", (code) => {
        assert.ok(!(out.stdout + out.stderr).includes(SECRET), "a secret leaked into the output");
        done({ ...out, code, result: out.stdout ? JSON.parse(out.stdout) : null });
      });
    });
  t.after(async () => {
    // The app holds this lock file open, so this finds exactly the one we started.
    const pids = await new Promise((done) => {
      let text = "";
      const lsof = spawn("lsof", ["-t", join(runtime, "app.lock")]);
      lsof.stdout.on("data", (d) => (text += d));
      lsof.on("close", () => done(text.split("\n").filter(Boolean)));
    });
    for (const pid of pids) process.kill(Number(pid));
    await rm(dir, { recursive: true });
  });
  return { dir, file, run, read: () => readFile(file, "utf8") };
}

const options = { concurrency: 4, timeout: 30_000 };
test("requests", options, async (t) => {
  await Promise.all([
    t.test("a pasted value is saved and reported by name only", async (t) => {
      const { dir, file, run, read } = await setup(t, `
        if (document.body.textContent.includes("hidden")) return; // not masked
        if ($("#message").textContent !== "Paste <b>it</b>") return;
        await type("${SECRET}"); key("s", { metaKey: true });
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
      const { file, run, read } = await setup(t, `await type("x"); $("#done").click(); (await button("Save and close")).click();`, null);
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
    t.test("a change on disk while editing asks first", async (t) => {
      const { file, run, read } = await setup(t, `
        await type("mine");
        (await button("Save mine over it")).click();
        await until(() => $("#state").textContent === ""); $("#done").click();`);
      const waiting = run(file, "--wait", "--focus", "A");
      await new Promise((r) => setTimeout(r, 4000));
      await writeFile(file, "A=agent\nB=2\n");
      assert.equal((await waiting).code, 0);
      assert.equal(await read(), "A=mine\r\nB=secret2 # note\r\n");
    }),
    t.test("an unedited file reloads", async (t) => {
      const { file, run } = await setup(t, `
        $("#reveal").click();
        await until(() => document.body.textContent.includes("fresh")); $("#done").click();`);
      const waiting = run(file, "--wait");
      await new Promise((r) => setTimeout(r, 4000));
      await writeFile(file, "A=fresh\n");
      assert.equal((await waiting).code, 10);
    }),
  ]);
});
