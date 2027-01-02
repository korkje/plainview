// @vitest-environment jsdom
import { afterEach, expect, test } from "vitest";
import { Viewer } from "../src";

let viewer: Viewer;
afterEach(() => viewer.destroy());

function open(text: string) {
  document.body.replaceChildren();
  viewer = new Viewer({ parent: document.body, text, env: true });
  return viewer;
}
const shown = () => document.body.textContent ?? "";

function type(text: string) {
  viewer.view.dispatch(viewer.view.state.replaceSelection(text));
}

test("masks every value, including stray and commented-out ones", () => {
  open('A=secret1\n# B=secret2\nC="secret3\nsecret4"\nsecret5\n# note');
  expect(shown()).not.toContain("secret");
  expect(shown()).toContain("# note");
  expect(document.querySelectorAll(".pv-mask")).toHaveLength(5);
});

test("reveals one value, or all", () => {
  open("A=secret1\nB=secret2");
  document.querySelector(".pv-mask")!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  expect(shown()).toContain("secret1");
  expect(shown()).not.toContain("secret2");
  viewer.revealAll(true);
  expect(shown()).toContain("secret2");
  viewer.revealAll(false);
  expect(shown()).not.toContain("secret");
});

test("a line in a value is not a comment, whatever it looks like", () => {
  open('# one\nA="x\n# two"\n  # three\nB=1\n# four');
  viewer.revealAll(true);
  expect([...document.querySelectorAll(".pv-comment")].map((e) => e.textContent)).toEqual(["# one", "  # three", "# four"]);
});

test("copying and searching do not take hidden values along", () => {
  open("A=secret1\nB=secret2");
  const copied = () => {
    let text: string | null = null;
    const event = Object.assign(new Event("copy", { bubbles: true, cancelable: true }), {
      clipboardData: { setData: (_: string, value: string) => (text = value), clearData() {} },
    });
    viewer.view.contentDOM.dispatchEvent(event);
    return text;
  };
  viewer.view.dispatch({ selection: { anchor: 0, head: viewer.text.length } });
  expect(copied()).toBe("A=••••••••\nB=••••••••");
  viewer.view.dispatch({ selection: { anchor: 4, head: 7 } });
  expect(copied()).toBe("••••••••");
  viewer.run("find");
  expect(document.querySelector<HTMLInputElement>("[name=search]")!.value).toBe("");
  viewer.revealAll(true);
  viewer.view.dispatch({ selection: { anchor: 0, head: 9 } });
  expect(copied() ?? "").not.toContain("•");
});

test("a missing key does not hide earlier unsaved changes", () => {
  open("A=1\n");
  viewer.focusKey("A");
  type("2");
  viewer.focusKey("B");
  expect(viewer.dirty).toBe(true);
});

test("nothing typed is lost while the text is replaced", () => {
  open("A=1");
  viewer.focusKey("A");
  viewer.frozen = true;
  type("2");
  expect(viewer.text).toBe("A=1");
  viewer.load("A=3");
  expect(viewer.text).toBe("A=3");
});

test("focusing a key shows only that value and selects it", () => {
  open('A=secret1\nB="secret2" # note');
  viewer.focusKey("B");
  expect(shown()).toContain("secret2");
  expect(shown()).not.toContain("secret1");
  type("new");
  expect(viewer.text).toBe('A=secret1\nB="new" # note');
  viewer.editing = false;
  expect(shown()).not.toContain("new");
});

test.each([
  ["A=1\n", "A=1\nKEY=x\n"],
  ["A=1", "A=1\nKEY=x"],
  ["", "KEY=x\n"],
])("adds a missing key to %j", (before, after) => {
  open(before);
  viewer.focusKey("KEY");
  expect(viewer.dirty).toBe(false);
  type("x");
  expect(viewer.dirty).toBe(true);
  expect(viewer.text).toBe(after);
});

test("files are read-only until editing starts", () => {
  open("A=1");
  expect(viewer.view.contentDOM.getAttribute("contenteditable")).toBe("false");
  viewer.editing = true;
  expect(viewer.view.contentDOM.getAttribute("contenteditable")).toBe("true");
});

test("loading new text keeps revealed values revealed and others hidden", () => {
  open("A=secret1\nB=secret2");
  document.querySelector(".pv-mask")!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  viewer.load("NEW=secret3\nA=secret1\nB=secret2");
  expect(viewer.text).toBe("NEW=secret3\nA=secret1\nB=secret2");
  expect(shown()).not.toContain("secret2");
  expect(shown()).not.toContain("secret3");
  expect(viewer.dirty).toBe(false);
});

test("marks lines that differ from another version", () => {
  document.body.replaceChildren();
  viewer = new Viewer({ parent: document.body, text: "A=1\nB=2", env: true, compareWith: "A=1\nB=3" });
  expect([...document.querySelectorAll(".pv-differs")].map((e) => e.textContent)).toEqual(["B=••••••••"]);
});

test("text typed while saving stays unsaved", () => {
  open("A=1");
  viewer.editing = true;
  type("x");
  const saving = viewer.text;
  type("y");
  viewer.markSaved(saving);
  expect(viewer.dirty).toBe(true);
});
