import { ask, loadMarkdown, openPalette, Tree, Viewer, type Change, type Item } from "@plainview/viewer";
import * as app from "./app";
import { settings } from "./settings";

const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
const main = $("main");

interface OpenFile {
  /** Relative to the folder if one is open, and otherwise complete. */
  path: string;
  env: boolean;
  exists: boolean;
  viewer: Viewer | null;
  /** The file in the last commit, if it has changed since. */
  original: string | null;
  showChanges: boolean;
  /** Whether rendered Markdown is shown in place of the text. Null for other files. */
  preview: boolean | null;
}

interface Place {
  path: string;
  line?: number;
}

const begin = await app.start();
const { folder } = begin;
let isRequest = begin.request;
let current: OpenFile | null = null;
let revealed = false;
let changes: Change[] = [];
const back: Place[] = [];
const forward: Place[] = [];
/** How many pieces of work in `exclusively` have not finished. */
let busy = 0;
let queue = Promise.resolve();
/** A change on disk that arrived while busy. */
let waiting: app.Document | null = null;

let toldUnsaved = false;

function render() {
  const unsaved = current?.viewer?.dirty ?? false;
  if (unsaved !== toldUnsaved) void app.setUnsaved((toldUnsaved = unsaved));
  const { viewer = null, env, exists, original, showChanges, preview } = current ?? ({} as Partial<OpenFile>);
  $("#path").textContent = current?.path ?? "";
  $("#path").title = current?.path ?? "";
  $("#edit").hidden = !viewer;
  $("#edit").textContent = viewer?.editing ? "Stop editing" : "Edit";
  $("#save").hidden = !viewer || (!viewer.editing && !viewer.differs);
  $("#state").textContent = viewer?.dirty ? "Unsaved changes" : viewer && !exists ? "New file" : "";
  $("#reveal").hidden = !env;
  $("#reveal").textContent = revealed ? "Hide values" : "Show values";
  $("#diff").hidden = original == null || preview === true;
  $("#diff").setAttribute("aria-pressed", String(showChanges));
  $("#preview").hidden = preview == null;
  $("#preview").textContent = preview ? "Source" : "Preview";
  $("#request").hidden = !isRequest;
}

function notify(text: string) {
  $("#notice").textContent = text;
  $("#notice").hidden = text === "";
}

/** Opens, saves and reloads one at a time, and not at all behind a question. */
function exclusively(work: () => Promise<void>): Promise<void> {
  if (document.querySelector("dialog")) return Promise.resolve();
  busy++;
  queue = queue
    .then(work)
    .catch((error) => notify(String(error)))
    .then(() => {
      if (--busy || !waiting) return;
      const disk = waiting;
      waiting = null;
      void exclusively(() => diskChanged(disk));
    });
  return queue;
}

// Opening files

function show(file: app.FileView, path: string, line?: number | null) {
  current?.viewer?.destroy();
  main.replaceChildren();
  notify("");
  revealed = false;
  waiting = null;
  const opened: OpenFile = {
    path, env: file.env, exists: file.document?.exists ?? true, viewer: null, original: null,
    showChanges: tree?.onlyChanged ?? false, preview: null,
  };
  current = opened;
  if (file.document) {
    const viewer = new Viewer({ parent: main, text: file.document.text, env: file.env, path, onChange: render });
    viewer.wrap = settings.wrap;
    opened.viewer = viewer;
    if (/\.(md|markdown)$/i.test(path)) void setPreview(!line && !opened.showChanges);
    if (line) viewer.goToLine(line);
    void loadOriginal(opened);
  } else {
    void showImage(opened);
  }
  render();
}

async function showImage(file: OpenFile) {
  const url = URL.createObjectURL(new Blob([await app.image()]));
  const image = new Image();
  image.alt = file.path;
  image.onload = () => URL.revokeObjectURL(url);
  image.src = url;
  if (file === current) main.append(image);
}

/** Opens a file in the folder, unless the user wants to stay with unsaved changes. */
const navigate = (to: Place, change?: Change, leaving = (place: Place) => { back.push(place); forward.length = 0; }) =>
  exclusively(async () => {
    if (!(await confirmLeave("Save and continue"))) return;
    const place = current && { path: current.path, line: current.viewer?.topLine };
    if (current?.path === to.path && to.line && current.viewer) {
      await setPreview(false);
      current.viewer.goToLine(to.line);
    } else if (change?.kind === "deleted") {
      showDeleted(to.path, await app.committed(to.path));
    } else {
      show(await app.openFile(to.path), to.path, to.line);
    }
    if (place && place.path !== to.path) leaving(place);
    await tree?.reveal(to.path);
  });

function go(from: Place[], to: Place[]) {
  const place = from.at(-1);
  if (!place || busy) return;
  void navigate(place, changes.find((c) => c.path === place.path), (left) => {
    from.pop();
    to.push(left);
  });
}

/** Shows the text a deleted file had in the last commit. */
function showDeleted(path: string, text: string | null) {
  current?.viewer?.destroy();
  current = { path, env: false, exists: false, viewer: null, original: null, showChanges: false, preview: null };
  main.replaceChildren();
  render();
  notify(text === null ? "This file was deleted." : "This file was deleted. Below is what it held in the last commit.");
  // A deleted .env file holds secrets as much as any other.
  const env = /(^|\/)\.env(\.[^/]*)?$/.test(path);
  if (text !== null) new Viewer({ parent: main, text, path, env }).wrap = settings.wrap;
}

async function loadOriginal(file: OpenFile) {
  const modified = changes.some((c) => c.path === file.path && c.kind === "modified");
  const original = modified && !file.env ? await app.committed(file.path) : null;
  if (file !== current) return;
  const first = file.original !== original;
  file.original = original;
  if (first) await file.viewer?.showChanges(file.showChanges ? original : null);
  render();
}

async function setPreview(preview: boolean) {
  const file = current;
  if (!file?.viewer || !/\.(md|markdown)$/i.test(file.path)) return;
  file.preview = preview;
  file.viewer.view.dom.hidden = preview;
  render();
  if (!preview) {
    main.querySelector(".pv-markdown")?.remove();
    file.viewer.view.requestMeasure();
    return;
  }
  const { renderMarkdown } = await loadMarkdown();
  if (file !== current || !file.preview) return;
  const old = main.querySelector(".pv-markdown");
  const article = renderMarkdown(file.viewer.text);
  const top = old?.scrollTop ?? 0;
  old?.remove();
  main.append(article);
  article.scrollTop = top;
  if (!old && document.activeElement === document.body) article.focus();
}

function followLink(event: MouseEvent) {
  const link = (event.target as Element).closest("a");
  if (!link) return;
  event.preventDefault();
  const target = link.getAttribute("href") ?? "";
  if (/^https?:/i.test(target)) {
    void app.openLink(target).catch((error) => notify(String(error)));
  } else if (folder && current && !/^[a-z]+:|^#/i.test(target)) {
    // The address is only used to work out `..` and the like.
    const url = new URL(target, `http://x/${target.startsWith("/") ? "" : current.path}`);
    void navigate({ path: decodeURIComponent(url.pathname.slice(1)) });
  }
}

// Saving and changes on disk

/** Returns whether everything is saved. */
async function save(overwrite: string | null = null): Promise<boolean> {
  if (!current?.viewer) return true;
  const { viewer } = current;
  const text = viewer.text;
  const result = await app.save(text, overwrite);
  if (result.kind === "conflict") return resolveConflict(result.disk);
  waiting = null;
  current.exists = true;
  viewer.markSaved(text);
  notify("");
  return !viewer.dirty;
}

async function reload(disk: app.Document) {
  if (!current?.viewer || !(await app.accept(disk.version))) return;
  current.exists = disk.exists;
  current.viewer.load(disk.text);
  if (current.preview) await setPreview(true);
  notify(disk.exists ? "" : "This file was deleted. Saving will create it again.");
}

/** Shows both versions and asks. Returns whether everything is saved. */
async function resolveConflict(disk: app.Document): Promise<boolean> {
  const { viewer, env, path } = current!;
  const body = document.createElement("div");
  body.className = "versions";
  const versions = [
    { title: "Yours", text: viewer!.text, other: disk.text },
    { title: "On disk", text: disk.text, other: viewer!.text },
  ];
  const viewers = versions.map(({ title, text, other }) => {
    const column = document.createElement("div");
    column.append(Object.assign(document.createElement("h3"), { textContent: title }));
    body.append(column);
    return new Viewer({ parent: column, text, env, path, compareWith: other });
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
    await reload(disk);
    return true;
  }
  notify("The file changed on disk. You will be asked again when you save.");
  return false;
}

async function diskChanged(disk: app.Document) {
  if (!current?.viewer) return;
  if (current.viewer.dirty) {
    await resolveConflict(disk);
  } else if (disk.problem) {
    notify(`The file changed on disk and cannot be shown: ${disk.problem}.`);
  } else {
    // An entry added for the request is not the user's work, so add it again.
    const added = current.viewer.differs;
    await reload(disk);
    if (added && begin.focus) current.viewer.focusKey(begin.focus);
  }
}

/** Returns whether it is fine to leave the file. */
async function confirmLeave(saveLabel: string): Promise<boolean> {
  if (!current?.viewer?.dirty) return true;
  const choice = await ask("Save your changes?", "They will be lost if you do not save them.", [
    { label: saveLabel, value: "save" },
    { label: "Don’t save", value: "discard" },
    { label: "Keep editing", value: "edit" },
  ], "edit");
  return choice === "discard" || (choice === "save" && (await save()));
}

const close = (cancelled: boolean) =>
  exclusively(async () => {
    if (cancelled || (await confirmLeave("Save and close"))) await app.finish(cancelled);
    else await app.keepOpen();
  });

const saveNow = () => exclusively(async () => void (await save()));

async function startEditing() {
  await setPreview(false);
  if (current?.viewer) current.viewer.editing = true;
}

function goTo({ line, focus }: { line: number | null; focus: string | null }) {
  if (!current?.viewer) return;
  if (focus) current.viewer.focusKey(focus);
  else if (line) void setPreview(false).then(() => current?.viewer?.goToLine(line));
}

// The folder

const tree = folder === null ? null : new Tree({
  parent: $("#sidebar"),
  list: app.list,
  onOpen: (path, change) => void navigate({ path }, change),
});

async function readChanges() {
  const found = await app.changes();
  changes = found ?? [];
  tree!.setChanges(changes);
  $("#changed").hidden = !found;
  $("#changed").textContent = changes.length ? `Changed (${changes.length})` : "Changed";
  if (current) await loadOriginal(current);
}

/** Runs `work` now and, if asked again meanwhile, once more when it is done. */
function latest(work: () => Promise<void>, pause: number) {
  let running = false;
  let again = false;
  return async function run() {
    if (running) return void (again = true);
    running = true;
    await work().catch((error) => notify(String(error)));
    await new Promise((resolve) => setTimeout(resolve, pause));
    running = false;
    if (again) {
      again = false;
      void run();
    }
  };
}
const refreshChanges = latest(readChanges, 1000);

function filter(onlyChanged: boolean) {
  tree!.onlyChanged = onlyChanged;
  $("#all").setAttribute("aria-pressed", String(!onlyChanged));
  $("#changed").setAttribute("aria-pressed", String(onlyChanged));
}

function findFile() {
  const fresh = app.index();
  openPalette<Item & Place>({
    placeholder: "Find a file by name",
    async query(text) {
      let found = await app.find(text);
      // The list may still be loading, or may not have the newest files.
      if (!found.length) {
        await fresh;
        found = await app.find(text);
      }
      const items = found.map((path) => {
        const at = path.lastIndexOf("/") + 1;
        return { path, label: path.slice(at), detail: path.slice(0, Math.max(at - 1, 0)) };
      });
      return { items, note: items.length ? "" : "No files found" };
    },
    onPick: (place) => void navigate(place),
  });
}

function searchFolder() {
  const selection = current?.viewer && !current.env ? current.viewer.selectedText : "";
  openPalette<Item & Place>({
    placeholder: "Search in this folder",
    initial: selection.includes("\n") ? "" : selection,
    async query(text) {
      const found = await app.search(text);
      if (!found) return null;
      const items = found.matches.map(({ path, line, text }) => ({ path, line, label: text, detail: `${path}:${line}` }));
      const note = found.more ? "Only the first 1,000 results are shown" : text && !items.length ? "Nothing found" : "";
      return { items, note };
    },
    onPick: (place) => void navigate(place),
  });
}

async function copyReference() {
  if (!current) return;
  const reference = current.viewer && !current.preview ? `${current.path}:${current.viewer.selectedLines}` : current.path;
  await navigator.clipboard.writeText(reference);
  $("#state").textContent = `Copied ${reference}`;
  setTimeout(render, 1500);
}

function resizeSidebar(event: PointerEvent) {
  const handle = $("#resize");
  handle.setPointerCapture(event.pointerId);
  handle.onpointermove = (move) => (settings.sidebar = move.clientX);
  handle.onpointerup = () => (handle.onpointermove = null);
}

// Controls

$("#message").textContent = begin.message ?? "Tell it when you are finished here.";
$("#reveal").onclick = () => {
  revealed = !revealed;
  current?.viewer?.revealAll(revealed);
  render();
};
$("#diff").onclick = () => {
  if (!current) return;
  current.showChanges = !current.showChanges;
  void current.viewer?.showChanges(current.showChanges ? current.original : null);
  render();
};
$("#preview").onclick = () => void setPreview(!current?.preview);
$("#edit").onclick = () => {
  if (current?.viewer?.editing) current.viewer.editing = false;
  else void startEditing();
};
$("#save").onclick = saveNow;
$("#done").onclick = () => close(false);
$("#cancel").onclick = () =>
  current?.viewer?.dirty
    ? exclusively(async () => {
        const choice = await ask("Cancel and lose your unsaved changes?", "Changes you already saved are kept.", [
          { label: "Keep editing", value: false },
          { label: "Cancel the request", value: true },
        ], false);
        if (choice) await app.finish(true);
      })
    : close(true);
$("#all").onclick = () => filter(false);
$("#changed").onclick = () => filter(true);
$("#resize").onpointerdown = resizeSidebar;
main.addEventListener("click", followLink);

const shortcuts: Record<string, () => void> = {
  s: saveNow,
  f: () => void setPreview(false).then(() => current?.viewer?.openSearch()),
  C: () => void copyReference().catch((error) => notify(String(error))),
  "=": () => settings.fontSize++,
  "+": () => settings.fontSize++,
  "-": () => settings.fontSize--,
  "0": () => (settings.fontSize = 13),
  ...(folder !== null && {
    p: findFile,
    F: searchFolder,
    "[": () => go(back, forward),
    "]": () => go(forward, back),
  }),
};

window.addEventListener("keydown", (event) => {
  if (document.querySelector("dialog")) return;
  const typing = (event.target as Element).closest("input, [contenteditable=true]");
  if (event.metaKey || event.ctrlKey) {
    const run = shortcuts[event.shiftKey ? event.key.toUpperCase() : event.key];
    if (!run || event.altKey) return;
    event.preventDefault();
    event.stopPropagation();
    run();
  } else if (event.altKey && event.code === "KeyZ") {
    event.preventDefault();
    settings.wrap = !settings.wrap;
  } else if (event.key === "e" && !typing && !event.altKey) {
    event.preventDefault();
    void startEditing();
  } else if (event.key === "Escape" && !event.defaultPrevented && current?.viewer) {
    current.viewer.editing = false;
  }
}, { capture: true });

settings.onChange = () => {
  if (current?.viewer) current.viewer.wrap = settings.wrap;
};

if (begin.file) {
  show(begin.file, begin.file.path, begin.line);
  goTo(begin);
  if (!current!.viewer?.editing) current!.viewer?.view.focus();
} else if (tree) {
  $("#sidebar").hidden = $("#resize").hidden = false;
  await tree.refresh([""]);
  tree.focus();
  void refreshChanges();
  const hint = document.createElement("p");
  hint.className = "hint";
  hint.textContent = "⌘P finds a file, and ⇧⌘F searches in all of them.";
  main.append(hint);
} else {
  const hint = document.createElement("p");
  hint.className = "hint";
  hint.textContent = "Open something to look at, or drop it here.";
  const buttons = [true, false].map((isFolder) => {
    const button = Object.assign(document.createElement("button"), { textContent: isFolder ? "Open folder" : "Open file" });
    button.onclick = () => void app.choose(isFolder);
    return button;
  });
  buttons[0]!.className = "primary";
  const row = Object.assign(document.createElement("div"), { className: "pv-buttons" });
  row.append(...buttons);
  hint.append(row);
  main.append(hint);
}
render();

await app.on("close", () => void close(false));
await app.on("goto", goTo);
await app.on("disk", (disk) => {
  if (busy) waiting = disk;
  else void exclusively(() => diskChanged(disk));
});
await app.on("withdrawn", () => {
  if (!current?.viewer?.dirty && !busy) return void app.finish(true);
  isRequest = false;
  notify("The request was withdrawn. Your unsaved changes are still here.");
  render();
});
if (tree) {
  await app.on("folders", ({ folders }) => void tree.refresh(folders));
  await app.on("changed", () => void refreshChanges());
  window.addEventListener("focus", () => void refreshChanges());
}
document.documentElement.dataset.ready = "";
