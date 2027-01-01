import { ask, Viewer } from "@plainview/viewer";
import * as app from "./app";

const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(selector)!;

const file = await app.start();
let isRequest = file.request;
let revealed = false;
let exists = file.document.exists;
/** Only one question at a time, and no saving or reloading behind it. */
let busy = false;
/** A change on disk that arrived while busy. */
let waiting: app.Document | null = null;

const viewer = new Viewer({ parent: $("main"), text: file.document.text, env: file.env, onChange: render });

function render() {
  $("#edit").textContent = viewer.editing ? "Stop editing" : "Edit";
  $("#save").hidden = !viewer.editing && !viewer.differs;
  $("#state").textContent = viewer.dirty ? "Unsaved changes" : exists ? "" : "New file";
  $("#request").hidden = !isRequest;
  $("#reveal").textContent = revealed ? "Hide values" : "Show values";
}

function notify(text: string) {
  $("#notice").textContent = text;
  $("#notice").hidden = text === "";
}

async function exclusively(work: () => Promise<void>) {
  if (busy) return;
  busy = true;
  try {
    await work();
  } catch (error) {
    notify(String(error));
  } finally {
    busy = false;
  }
  if (waiting) {
    const disk = waiting;
    waiting = null;
    void exclusively(() => diskChanged(disk));
  }
}

/** Returns whether everything is saved. */
async function save(overwrite: string | null = null): Promise<boolean> {
  const text = viewer.text;
  const result = await app.save(text, overwrite);
  if (result.kind === "conflict") return resolveConflict(result.disk);
  waiting = null;
  exists = true;
  viewer.markSaved(text);
  notify("");
  return !viewer.dirty;
}

async function show(disk: app.Document) {
  if (!(await app.accept(disk.version))) return;
  exists = disk.exists;
  viewer.load(disk.text);
  notify(disk.exists ? "" : "This file was deleted. Saving will create it again.");
}

/** Shows both versions and asks. Returns whether everything is saved. */
async function resolveConflict(disk: app.Document): Promise<boolean> {
  const body = document.createElement("div");
  body.className = "versions";
  const versions = [
    { title: "Yours", text: viewer.text, other: disk.text },
    { title: "On disk", text: disk.text, other: viewer.text },
  ];
  const viewers = versions.map(({ title, text, other }) => {
    const column = document.createElement("div");
    column.append(Object.assign(document.createElement("h3"), { textContent: title }));
    body.append(column);
    return new Viewer({ parent: column, text, env: file.env, compareWith: other });
  });
  if (!disk.exists) body.lastElementChild!.append("The file was deleted.");
  if (disk.problem) body.lastElementChild!.append(disk.problem);
  const theirs = disk.exists && !disk.problem ? [{ label: "Use the one on disk", value: "theirs" }] : [];
  const choice = await ask("The file changed on disk while you were editing", body, [
    { label: "Keep editing", value: "edit" },
    ...theirs,
    { label: "Save mine over it", value: "mine" },
  ], "edit");
  viewers.forEach((v) => v.destroy());
  if (choice === "mine") return save(disk.version);
  if (choice === "theirs") {
    await show(disk);
    return true;
  }
  notify("The file changed on disk. You will be asked again when you save.");
  return false;
}

async function diskChanged(disk: app.Document) {
  if (viewer.dirty) {
    await resolveConflict(disk);
  } else if (disk.problem) {
    notify(`The file changed on disk and cannot be shown: ${disk.problem}.`);
  } else {
    // An entry added for the request is not the user's work, so add it again.
    const added = viewer.differs;
    await show(disk);
    if (added && file.focus) viewer.focusKey(file.focus);
  }
}

/** Returns whether it is fine to close. */
async function confirmClose(): Promise<boolean> {
  if (!viewer.dirty) return true;
  const choice = await ask("Save your changes?", "They will be lost if you do not save them.", [
    { label: "Save and close", value: "save" },
    { label: "Don’t save", value: "discard" },
    { label: "Keep editing", value: "edit" },
  ], "edit");
  return choice === "discard" || (choice === "save" && (await save()));
}

const close = (cancelled: boolean) =>
  exclusively(async () => {
    if (cancelled || (await confirmClose())) await app.finish(cancelled);
    else await app.keepOpen();
  });

const saveNow = () => exclusively(async () => void (await save()));

function goTo({ line, focus }: { line: number | null; focus: string | null }) {
  if (focus) viewer.focusKey(focus);
  else if (line) viewer.goToLine(line);
}

$("#path").textContent = file.path;
$("#path").title = file.path;
$("#message").textContent = file.message ?? "Tell it when you are finished with this file.";
$("#reveal").hidden = !file.env;
$("#reveal").onclick = () => {
  revealed = !revealed;
  viewer.revealAll(revealed);
  render();
};
$("#edit").onclick = () => (viewer.editing = !viewer.editing);
$("#save").onclick = saveNow;
$("#done").onclick = () => close(false);
$("#cancel").onclick = () =>
  viewer.dirty
    ? exclusively(async () => {
        const choice = await ask("Cancel and lose your unsaved changes?", "Changes you already saved are kept.", [
          { label: "Keep editing", value: false },
          { label: "Cancel the request", value: true },
        ], false);
        if (choice) await app.finish(true);
      })
    : close(true);

window.addEventListener("keydown", (event) => {
  if (document.querySelector("dialog")) return;
  const typing = (event.target as Element).closest("input, [contenteditable=true]");
  if ((event.metaKey || event.ctrlKey) && event.key === "s") {
    event.preventDefault();
    void saveNow();
  } else if (event.key === "e" && !typing && !event.metaKey && !event.ctrlKey && !event.altKey) {
    event.preventDefault();
    viewer.editing = true;
  } else if (event.key === "Escape" && !event.defaultPrevented) {
    viewer.editing = false;
  }
});

goTo(file);
render();
if (!viewer.editing) viewer.view.focus();

await app.on("close", () => void close(false));
await app.on("goto", goTo);
await app.on("disk", (disk) => {
  if (busy) waiting = disk;
  else void exclusively(() => diskChanged(disk));
});
await app.on("withdrawn", () => {
  if (!viewer.dirty && !busy) return void app.finish(true);
  isRequest = false;
  notify("The request was withdrawn. Your unsaved changes are still here.");
  render();
});
document.documentElement.dataset.ready = "";
