// Drives the real app through the real command. Needs the app built with the
// `e2e` feature: see `pnpm e2e` in package.json.
import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { promisify } from "node:util";

const exe = process.platform === "win32" ? ".exe" : "";
const bin = resolve(`target/debug/plainview${exe}`);
export const app = resolve(`target/debug/plainview-app${exe}`);
/** The key that shortcuts are taken with, as a property of a keyboard event. */
export const MOD = process.platform === "darwin" ? "metaKey" : "ctrlKey";
// Tiles of each test file. CI's Windows screen holds only two side by side, and
// its machines are slow to start eight apps at once.
export const together = process.platform === "darwin" ? 4 : 2;
export const SECRET = "sk_test_do_not_leak";

/**
 * On macOS the windows stay invisible and never take the focus, so that you can go on
 * working. Dialogs and the system's shortcuts need a window in front, so those tests
 * only run with PLAINVIEW_E2E_SHOW=1, as they do on GitHub.
 */
export const quiet = process.platform === "darwin" && !process.env.PLAINVIEW_E2E_SHOW;
/** What to give `skip` for those tests. They are for macOS only. */
export const inFront = process.platform !== "darwin" || (quiet && "needs PLAINVIEW_E2E_SHOW=1");

/** Runs in the page, before `script`. */
const helpers = `
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const note = (text) => window.__TAURI_INTERNALS__.invoke("note", { text: Math.round(performance.now()) + " " + text });
  const until = async (find) => {
    for (const start = Date.now(), told = { yet: false };;) {
      const found = find(); if (found) return found;
      if (!told.yet && Date.now() - start > 5000) {
        told.yet = true;
        void note("waiting for " + find + " hidden=" + document.hidden + " focus=" + document.hasFocus() + " top=" + $(".cm-scroller")?.scrollTop + "\\n" + document.body?.innerText.slice(0, 600));
      }
      await sleep(20);
    }
  };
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
    await note("starting"); ${script}
    await note("finished"); })().catch((error) => window.top === window && window.__TAURI_INTERNALS__.invoke("note", { text: "failed: " + error }));`);
  const slot = takeSlot(t);
  const env = { ...process.env, PLAINVIEW_E2E_SLOT: String(slot), PLAINVIEW_RUNTIME_DIR: runtime, PLAINVIEW_E2E_SCRIPT: page };
  if (quiet) env.PLAINVIEW_E2E_QUIET = "1";
  // Apps otherwise share one browser process on Windows, and one that starts
  // while it is shutting down stays blank.
  if (process.platform === "win32") env.WEBVIEW2_USER_DATA_FOLDER = join(runtime, "webview");
  const run = (...args) =>
    new Promise((done) => {
      const child = spawn(bin, args, { env, timeout: 45_000 });
      const out = { stdout: "", stderr: "" };
      child.stdout.on("data", (d) => (out.stdout += d));
      child.stderr.on("data", (d) => (out.stderr += d));
      child.on("close", async (code) => {
        if (code === null) console.error(`${t.name} hangs: ${await readFile(join(runtime, "notes.txt"), "utf8").catch(() => "the page never started")}`);
        assert.ok(!(out.stdout + out.stderr).includes(SECRET), "a secret leaked into the output");
        done({ ...out, code, result: out.stdout.startsWith("{") ? JSON.parse(out.stdout) : null });
      });
    });
  t.after(async () => {
    const pid = await readFile(join(runtime, "app.pid"), "utf8").catch(() => null);
    try {
      if (pid) process.kill(Number(pid));
    } catch (error) {
      if (error.code !== "ESRCH") throw error; // It has already quit.
    }
    // Windows takes a moment to let go of a stopped program's files.
    await rm(dir, { recursive: true, maxRetries: 20, retryDelay: 100 }).catch((error) => {
      // The browser's own processes can outlive the app and hold their files.
      if (process.platform !== "win32") throw error;
    });
  });
  /** Waits until the page has noted `text`. Every page notes when it starts. */
  const noted = async (text = "starting") => {
    for (const end = Date.now() + 30_000; Date.now() < end; await new Promise((r) => setTimeout(r, 100))) {
      if ((await readFile(join(runtime, "notes.txt"), "utf8").catch(() => "")).includes(text)) return;
    }
    assert.fail(`the page never noted "${text}"`);
  };
  return { dir, file, run, env, noted, read: () => readFile(file, "utf8") };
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
