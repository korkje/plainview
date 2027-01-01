import assert from "node:assert/strict";
import { readFile, rm, symlink, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { MOD, project, setup, together } from "./app.mjs";

// A scenario that works ends with Done (10 or 0). One that does not times out,
// because the page waits for something that never comes.
const helpers = `
  const row = (name) => until(() => [...document.querySelectorAll(".pv-row")].find((r) => r.querySelector(".name").textContent === name));
  const result = (text) => until(() => [...document.querySelectorAll("[role=option]")].find((r) => r.textContent.includes(text)));
  const showing = (text) => until(() => $("main").textContent.includes(text));
  const at = (path) => until(() => $("#path").textContent.replaceAll("\\\\", "/") === path);
  const query = async (text) => { const input = await until(() => $(".pv-palette input")); input.value = text; input.dispatchEvent(new Event("input")); };
  const press = (key, more) => document.body.dispatchEvent(new KeyboardEvent("keydown", { key, ${MOD}: true, bubbles: true, cancelable: true, ...more }));
  const done = () => $("#done").click();
`;

async function open(t, script, prepare = async () => {}) {
  const { dir, run } = await setup(t, helpers + script);
  const files = await project(dir);
  await prepare(files);
  const waiting = run(files.root, "--wait");
  return { ...files, waiting };
}

test("folders", { concurrency: together, timeout: 120_000 }, async (t) => {
  await Promise.all([
    t.test("the tree opens folders and files, with highlighting", async (t) => {
      const { waiting } = await open(t, `
        if (!(await row("node_modules")).classList.contains("ignored")) return;
        (await row("src")).click(); (await row("other.ts")).click();
        await showing("const other"); await until(() => $(".pv-keyword")); done();`);
      assert.equal((await waiting).code, 10);
    }),
    t.test("the finder opens a file, and back returns", async (t) => {
      const { waiting } = await open(t, `
        press("p"); await query("other"); (await result("other.ts")).click(); await at("src/other.ts");
        press("p"); await query("dpmain"); (await result("main.ts")).click(); await at("src/deep/main.ts");
        await row("main.ts");
        press("["); await at("src/other.ts"); press("]"); await at("src/deep/main.ts"); done();`);
      assert.equal((await waiting).code, 10);
    }),
    t.test("search goes to the line", async (t) => {
      const { waiting } = await open(t, `
        press("F", { shiftKey: true }); await query("needle");
        const found = await result("main.ts:201");
        if (document.querySelectorAll("[role=option]").length !== 1) return;
        found.click(); await showing("export const needle"); done();`);
      assert.equal((await waiting).code, 10);
    }),
    t.test("new files and changes appear by themselves", async (t) => {
      const { waiting, write } = await open(t, `
        await row("fresh.ts");
        await until(() => $("#changed").textContent === "Changed 2");
        $("#changed").click(); (await row("other.ts")).click();
        await showing("const other = 2"); await showing("const other = 3");
        if (!$(".cm-deletedChunk")) return;
        $("#diff").click(); await until(() => !$(".cm-deletedChunk")); done();`);
      await new Promise((r) => setTimeout(r, 2500));
      await write("fresh.ts", "new\n");
      await write("src/other.ts", "const other = 3;\n");
      assert.equal((await waiting).code, 10);
    }),
    t.test("a deleted file shows what it held", async (t) => {
      const { waiting } = await open(t, `
        await until(() => $("#changed").textContent === "Changed 1");
        $("#changed").click(); (await row("other.ts")).click(); await showing("const other = 2"); done();`,
        ({ root }) => rm(join(root, "src/other.ts")));
      assert.equal((await waiting).code, 10);
    }),
    t.test("long lines can be wrapped, and only then is there a button for it", async (t) => {
      const { waiting } = await open(t, `
        (await row("long.txt")).click(); await until(() => !$("#wrap").hidden);
        // The setting is remembered, so an earlier run may have left it on.
        if ($("#wrap").getAttribute("aria-pressed") === "true") { $("#wrap").click(); await sleep(100); }
        const line = () => $(".cm-line");
        const height = line().offsetHeight;
        $("#wrap").click(); await until(() => line().offsetHeight > height * 1.5);
        if ($("#wrap").hidden || $("#wrap").getAttribute("aria-pressed") !== "true") return;
        // What is wrapped starts as far in as the line does.
        const text = document.createTreeWalker(line(), NodeFilter.SHOW_TEXT).nextNode();
        // The first letter after a break can have a place at the end of the line above too.
        const box = (n) => { const range = document.createRange(); range.setStart(text, n); range.setEnd(text, n + 1); return [...range.getClientRects()].at(-1); };
        const first = box(4);
        let n = 5; while (box(n).top < first.bottom) n++;
        if (Math.abs(box(n).left - first.left) > 1) return;
        $("#wrap").click(); await until(() => line().offsetHeight === height);
        if ($("#wrap").hidden) return;
        (await row("short.txt")).click(); await at("short.txt"); await until(() => $("#wrap").hidden); done();`,
        async ({ write }) => {
          await write("long.txt", `    ${"word ".repeat(200)}\n`);
          await write("short.txt", "a\n");
        });
      assert.equal((await waiting).code, 10);
    }),
    // Making links takes special rights on Windows.
    t.test("a link out of the folder says where it leads", { skip: process.platform === "win32" }, async (t) => {
      const { waiting } = await open(t, `
        (await row("link.txt")).click(); await showing("outside");
        if (/^link\\.txt\\s→ \\/.*\\/target\\.txt$/.test($("#path").textContent)) done();`,
        async ({ root }) => {
          await writeFile(join(root, "../target.txt"), "outside\n");
          await symlink("../target.txt", join(root, "link.txt"));
        });
      assert.equal((await waiting).code, 10);
    }),
    t.test("Markdown is rendered safely, and its links work", async (t) => {
      const { waiting } = await open(t, `
        (await row("README.md")).click();
        const link = await until(() => $(".pv-markdown a"));
        if ($(".pv-markdown h1").textContent !== "Title" || $(".pv-markdown [onerror]")) return;
        link.click(); await at("src/deep/main.ts"); done();`);
      assert.equal((await waiting).code, 10);
    }),
    t.test("leaving a file with unsaved changes asks, and the save is reported", async (t) => {
      const { waiting, root } = await open(t, `
        (await row("src")).click(); (await row("other.ts")).click(); await showing("const other");
        $("#edit").click(); await until(() => document.activeElement.isContentEditable); await type("// hi ");
        (await row(".gitignore")).click(); (await button("Save")).click();
        await at(".gitignore"); done();`);
      const { code, result } = await waiting;
      assert.equal(code, 0);
      assert.deepEqual(result, { version: 1, id: result.id, status: "saved" });
      assert.equal(await readFile(join(root, "src/other.ts"), "utf8"), "// hi const other = 2;\n");
    }),
  ]);
});
