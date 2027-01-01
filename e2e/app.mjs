// Drives the real app through the real command. Needs the app built with the
// `e2e` feature: see `pnpm e2e` in package.json.
import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { promisify } from "node:util";

const bin = resolve("target/debug/plainview");
export const SECRET = "sk_test_do_not_leak";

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

// Each test file is its own process, with one row of the screen.
const slots = new Set();
function takeSlot(t) {
  const first = process.argv[1].includes("folder") ? 4 : 0;
  const slot = [0, 1, 2, 3].map((n) => first + n).find((n) => !slots.has(n)) ?? first;
  slots.add(slot);
  t.after(() => slots.delete(slot));
  return slot;
}

export async function setup(t, script, contents = "A=1\r\nB=secret2 # note\r\n") {
  const dir = await mkdtemp(join(tmpdir(), "plainview-e2e-"));
  const file = join(dir, ".env");
  const page = join(dir, "page.js");
  const runtime = join(dir, "run");
  if (contents !== null) await writeFile(file, contents);
  await writeFile(page, `(async () => { if (window.top !== window) return; ${helpers} await loaded();
    setTimeout(() => { localStorage.setItem("stuck", document.body.innerText.slice(0, 600) + " top=" + $(".cm-scroller")?.scrollTop + " hidden=" + document.hidden); }, 7000);
    ${script} })();`);
  const slot = takeSlot(t);
  const env = { ...process.env, PLAINVIEW_E2E_SLOT: String(slot), PLAINVIEW_RUNTIME_DIR: runtime, PLAINVIEW_E2E_SCRIPT: page };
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
    for (const pid of pids) {
      try {
        process.kill(Number(pid));
      } catch (error) {
        if (error.code !== "ESRCH") throw error; // It has already quit.
      }
    }
    await rm(dir, { recursive: true });
  });
  return { dir, file, run, read: () => readFile(file, "utf8") };
}

/** Creates a small Git project next to the other files. */
export async function project(dir) {
  const root = join(dir, "project");
  const write = async (path, text) => {
    await mkdir(dirname(join(root, path)), { recursive: true });
    await writeFile(join(root, path), text);
  };
  await write(".gitignore", "node_modules/\n.env\n");
  await write("node_modules/pkg/index.js", "needle\n");
  await write("src/deep/main.ts", `${"// filler\n".repeat(200)}export const needle = 1;\n`);
  await write("src/other.ts", "const other = 2;\n");
  await write("README.md", "# Title\n\n[main](src/deep/main.ts)\n\n<img src=x onerror=\"document.title='bad'\">\n");
  const git = (...args) =>
    promisify(execFile)("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", ...args], { cwd: root });
  await git("init", "-q");
  await git("add", ".");
  await git("commit", "-qm", "x");
  return { root, write, git };
}
