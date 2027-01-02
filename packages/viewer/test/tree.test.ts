// @vitest-environment jsdom
import { beforeAll, expect, test } from "vitest";
import { Tree } from "../src/tree";

beforeAll(() => {
  globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} };
});

const file = (name: string, folder = false) => ({ name, folder, ignored: false });

test("tells a screen reader where each row is and what changed", async () => {
  const folders: Record<string, ReturnType<typeof file>[]> = {
    "": [file("src", true), ...Array.from({ length: 50 }, (_, i) => file(`${i}.txt`))],
    src: [file("a.ts"), file("b.ts")],
  };
  document.body.replaceChildren();
  const tree = new Tree({ parent: document.body, list: async (path) => folders[path]!, onOpen: () => {} });
  await tree.refresh([""]);
  await tree.reveal("src/b.ts");
  tree.setChanges([{ path: "src/b.ts", kind: "modified" }]);
  const said = () => [...document.querySelectorAll(".pv-row")].map((row) =>
    `${row.getAttribute("aria-label")} ${row.getAttribute("aria-posinset")}/${row.getAttribute("aria-setsize")}`);
  // Only some of the rows are drawn.
  expect(said().length).toBeLessThan(20);
  expect(said().slice(0, 4)).toEqual(["src, contains changes 1/51", "a.ts 1/2", "b.ts, modified 2/2", "0.txt 2/51"]);
  tree.onlyChanged = true;
  expect(said()).toEqual(["b.ts, modified, src 1/1"]);
});
