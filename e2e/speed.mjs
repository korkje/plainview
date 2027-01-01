// Measures the release build against the targets in SPEC.md. Run `pnpm speed`.
// Times run from starting the command until the page has drawn what it opened.
import { spawn, spawnSync } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const bin = resolve("target/speed/release/plainview");
const dir = await mkdtemp(join(tmpdir(), "plainview-speed-"));
const page = join(dir, "page.js");
const env = { ...process.env, PLAINVIEW_RUNTIME_DIR: join(dir, "run"), PLAINVIEW_E2E_SCRIPT: page };
const run = (path, expected = 10) =>
  new Promise((done, fail) => {
    const start = performance.now();
    spawn(bin, [path, "--wait", "--timeout", "8"], { env }).on("close", (code) => {
      // A moment for the app to get ready again, as there would be in real use.
      if (code === expected) setTimeout(done, 600, performance.now() - start);
      else fail(new Error(`${path} ended with ${code}`));
    });
  });
// The spare window already has the old script, so start again after changing it.
const script = async (until, then = "") => {
  await writeFile(page, `(async () => {
  const frame = () => new Promise(requestAnimationFrame);
  while (!(document.documentElement?.dataset.ready === "" && ${until})) await frame();
  await frame(); ${then} document.querySelector("#done").click();
})();`);
  await stop();
};
const stop = async () => {
  const pids = spawnSync("lsof", ["-t", join(dir, "run/app.lock")]).stdout.toString().split("\n").filter(Boolean);
  for (const pid of pids) process.kill(Number(pid));
  await new Promise((r) => setTimeout(r, 300));
};
const report = (name, times, target) => {
  const sorted = times.toSorted((a, b) => a - b);
  console.log(`${name.padEnd(38)} ${String(Math.round(sorted[sorted.length >> 1])).padStart(5)} ms   (${times.map(Math.round).join(", ")})   target ${target}`);
};
const repeat = async (n, work) => {
  const times = [];
  for (let i = 0; i < n; i++) times.push(await work());
  return times;
};

try {
  const small = join(dir, "small.ts");
  const large = join(dir, "large.ts");
  const project = join(dir, "project");
  await writeFile(small, "export const a = 1;\n".repeat(200));
  await writeFile(large, 'export const value = { name: "text", count: 12 }; // a line\n'.repeat(175_000));
  for (let i = 0; i < 500; i++) {
    const folder = join(project, `folder-${i % 20}`, `part-${i}`);
    await mkdir(folder, { recursive: true });
    await Promise.all(Array.from({ length: 100 }, (_, n) => writeFile(join(folder, `file-${n}.ts`), `export const n = ${n};\n`)));
  }
  const text = `document.querySelector(".cm-line")`;
  await script(text);
  report("Small file, cold start", await repeat(5, async () => { await stop(); return run(small); }), 700);
  await run(small);
  report("Small file, app running", await repeat(7, () => run(small)), 150);
  report("10 MB file, app running", await repeat(3, () => run(large)), "-");
  await script(`document.querySelectorAll(".pv-row").length > 5`);
  await run(project);
  report("Folder with 50,000 files, app running", await repeat(5, () => run(project)), 1000);
  // The page times these itself and passes the result on as the length of a pause.
  const ask = (keys, text) => `
    await new Promise((r) => setTimeout(r, 1000));
    const began = performance.now();
    document.body.dispatchEvent(new KeyboardEvent("keydown", { ...${JSON.stringify(keys)}, metaKey: true, bubbles: true }));
    const input = document.querySelector(".pv-palette input");
    input.value = ${JSON.stringify(text)}; input.dispatchEvent(new Event("input"));
    while (![...document.querySelectorAll("[role=option]")].some((o) => o.textContent.includes("42"))) await frame();
    await frame();
    document.title = String(performance.now() - began);
    document.querySelector(".pv-palette").dispatchEvent(new Event("cancel"));
    await window.__TAURI_INTERNALS__.invoke("open_file", { path: "result.txt" });
    await window.__TAURI_INTERNALS__.invoke("save", { text: document.title, overwrite: null });`;
  const result = join(project, "result.txt");
  for (const [name, keys, text] of [["Find among 50,000 files", { key: "p" }, "f7p7file42"], ["Search in 50,000 files", { key: "F", shiftKey: true }, "const n = 42"]]) {
    await writeFile(result, "");
    await script(`document.querySelectorAll(".pv-row").length > 5`, ask(keys, text));
    report(name, await repeat(3, async () => {
      await run(project, 0);
      return Number(await readFile(result, "utf8"));
    }), "-");
  }
  await script(text);
  await run(small);
  const pid = spawnSync("lsof", ["-t", join(dir, "run/app.lock")]).stdout.toString().trim();
  console.log("App memory with no windows:", Math.round(Number(spawnSync("ps", ["-o", "rss=", "-p", pid]).stdout) / 1024), "MB");
} finally {
  await stop();
  await rm(dir, { recursive: true });
}
