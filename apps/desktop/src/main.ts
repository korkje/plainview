import { ask, isCommand, isMac, isWindows, loadMarkdown, openPalette, shortcut, Tree, Viewer, type Change, type Item } from "@plainview/viewer";
import * as app from "./app";
import { settings } from "./settings";
import { drawButtons } from "./window-buttons";

const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
const main = $("main");

interface OpenFile {
  /** Where a link leads, if the file is not where its path says. */
  real: string | null;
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

document.documentElement.toggleAttribute("data-mac", isMac);
$("#save").title = `Save (${shortcut("S")})`;
$("#wrap").title = `Wrap long lines (${isMac ? "⌥Z" : "Alt+Z"})`;
$("#done").title = shortcut(isMac ? "↩" : "Enter");
if (isWindows) $("#done").after($("#cancel"));
$("#more").hidden = isMac;
$("#more").onclick = () => void app.showMenu();

// The page draws the title bar. Only macOS puts its own buttons in it.
void app.windowButtons().then((buttons) => {
  if (!buttons) return;
  const root = document.documentElement;
  let end: number;
  if ("over" in buttons) {
    root.style.setProperty("--bar", `${buttons.over[0] * 2}px`);
    end = buttons.over[1];
  } else {
    end = drawButtons(buttons.draw, () => void close(false));
  }
  root.toggleAttribute("data-buttons", end > 0);
  root.style.setProperty("--buttons", `${end}px`);
});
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

const press = (button: string, pressed: boolean) => $(button).setAttribute("aria-pressed", String(pressed));

/** Where the name of the file begins. */
const nameStart = (path: string) => Math.max(path.lastIndexOf("/"), isWindows ? path.lastIndexOf("\\") : -1) + 1;
const baseName = (path: string) => path.slice(nameStart(path));
/** As the system writes it. Inside the app it is always `/`. */
const written = (path: string) => (isWindows ? path.replaceAll("/", "\\") : path);

/** Shows the name first and foremost, and the folders around it quietly. */
function showPath({ path, real }: { path: string; real: string | null }) {
  // A request says which file it is about, in full.
  const at = nameStart(path);
  const folders = document.createElement("span");
  folders.textContent = isRequest && folder === null ? "" : written(path.slice(0, at));
  const name = document.createElement("b");
  name.textContent = path.slice(at);
  $("#path").replaceChildren(folders, name);
  $("#path").title = written(path);
  if (!real) return;
  const target = document.createElement("span");
  target.textContent = `\u00a0→ ${written(real)}`;
  $("#path").append(target);
  $("#path").title += ` → ${written(real)}`;
}

let offered = "";

/** Tells the menu bar what can be done now. */
function offer() {
  const titles = Object.entries(commands).flatMap(([id, [title]]) => {
    const text = title();
    return text === null ? [] : [[id, text]];
  });
  const text = JSON.stringify(titles);
  if (text !== offered) void app.setMenu(Object.fromEntries(titles));
  offered = text;
}

let toldUnsaved = false;

function render() {
  const unsaved = current?.viewer?.dirty ?? false;
  if (unsaved !== toldUnsaved) void app.setUnsaved((toldUnsaved = unsaved));
  const { viewer = null, env, exists, original, showChanges, preview } = current ?? ({} as Partial<OpenFile>);
  showPath(current ?? { path: "", real: null });
  // Labels stay the same, so that nothing moves when a button is used.
  $("#wrap").hidden = !viewer?.hasLongLines || preview === true;
  press("#wrap", settings.wrap);
  $("#edit").hidden = !viewer;
  press("#edit", viewer?.editing ?? false);
  $("#save").hidden = !viewer?.dirty;
  $("#state").textContent = viewer?.dirty ? "Edited" : viewer && !exists ? "New file" : "";
  $("#state").classList.toggle("unsaved", viewer?.dirty ?? false);
  $("#done").textContent = viewer?.dirty ? "Save and Finish" : "Done";
  $("#reveal").hidden = !env || !viewer;
  press("#reveal", revealed);
  $("#diff").hidden = original == null || preview === true;
  press("#diff", showChanges ?? false);
  $("#preview").hidden = preview == null;
  press("#preview", preview ?? false);
  $("#request").hidden = !isRequest;
  // A request is not the time for it.
  $("#update").hidden = !newer || isRequest;
  $("#update").textContent = updating ? "Updating…" : "Update";
  $("#update").title = `Get plainview ${newer}. Your windows open again afterwards.`;
  $<HTMLButtonElement>("#update").disabled = updating;
  offer();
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
    real: folder === null || file.path === `${folder.replace(/\/$/, "")}/${path}` ? null : file.path,
  };
  current = opened;
  if (file.document) {
    const viewer = new Viewer({ parent: main, text: file.document.text, env: file.env, path, onChange: render, describedBy: isRequest ? `message about${file.env ? " told" : ""}` : undefined });
    viewer.wrap = settings.wrap;
    opened.viewer = viewer;
    if (canPreview(opened)) void setPreview(!line && !opened.showChanges);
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
    if (!(await confirmLeave())) return;
    const left = current?.viewer;
    const place = current && { path: current.path, line: left?.topLine };
    if (current?.path === to.path && to.line && current.viewer) {
      await setPreview(false);
      current.viewer.goToLine(to.line);
    } else {
      // What is typed from here on would be lost.
      if (left) left.frozen = true;
      try {
        if (change?.kind === "deleted") showDeleted(to.path, await app.committed(to.path));
        else show(await app.openFile(to.path), to.path, to.line);
      } finally {
        if (left) left.frozen = false;
      }
    }
    if (place && place.path !== to.path) leaving(place);
    offer();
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
  current = { path, env: false, exists: false, viewer: null, original: null, showChanges: false, preview: null, real: null };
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

/** Not for .env files, whatever they are called, because that would show their values. */
const canPreview = ({ path, env }: OpenFile) => !env && /\.(md|markdown)$/i.test(path);

async function setPreview(preview: boolean) {
  const file = current;
  if (!file?.viewer || !canPreview(file)) return;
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

/** Returns false if the file has changed again since. */
async function reload(disk: app.Document): Promise<boolean> {
  if (!current?.viewer) return false;
  const { viewer } = current;
  viewer.frozen = true;
  try {
    if (!(await app.accept(disk.version))) return false;
    viewer.load(disk.text);
  } finally {
    viewer.frozen = false;
  }
  current.exists = disk.exists;
  if (current.preview) await setPreview(true);
  notify(disk.exists ? "" : "This file was deleted. Saving will create it again.");
  return true;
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
  const theirs = disk.exists && !disk.problem ? [{ label: "Use Version on Disk", value: "theirs" }] : [];
  const choice = await ask(`“${baseName(path)}” changed on disk while you were editing it.`, body, [
    { label: "Keep Editing", value: "edit" },
    ...theirs,
    { label: "Save Yours", value: "mine" },
  ], "edit");
  viewers.forEach((v) => v.destroy());
  if (choice === "mine") return save(disk.version);
  if (choice === "theirs") {
    if (await reload(disk)) return true;
    notify("The file changed once more, so nothing was replaced. Yours is still here.");
    return false;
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
async function confirmLeave(): Promise<boolean> {
  if (!current?.viewer?.dirty) return true;
  const choice = await ask(`Do you want to save the changes you made to “${baseName(current.path)}”?`, "Your changes will be lost if you don’t save them.", [
    { label: "Save", value: "save" },
    { label: "Don’t Save", value: "discard" },
    { label: "Cancel", value: "edit" },
  ], "edit");
  return choice === "discard" || (choice === "save" && (await save()));
}

const close = (cancelled: boolean) =>
  exclusively(async () => {
    if (cancelled || (await confirmLeave())) await app.finish(cancelled);
    else await app.keepOpen();
  });

/** The button says that it saves, so it does not ask. */
const done = () =>
  exclusively(async () => {
    const button = $<HTMLButtonElement>("#done");
    button.disabled = true;
    try {
      if (!current?.viewer?.dirty || (await save())) await app.finish(false);
    } finally {
      button.disabled = false;
    }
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

// Updates

let newer: string | null = null;
let updating = false;

function offerUpdate(version: string | null) {
  newer = version;
  updating = false;
  render();
}

async function update() {
  const version = newer;
  updating = true;
  render();
  let command: string | null = null;
  try {
    command = await app.update();
    // Otherwise it is about to close the windows, or someone chose to stay.
    if (command) updating = false;
  } catch (error) {
    updating = false;
    notify(String(error));
  }
  render();
  if (!command) return;
  const body = document.createElement("div");
  body.append("Run this in a terminal:", Object.assign(document.createElement("code"), { textContent: command }));
  const choice = await ask(`plainview ${version} is out`, body, [{ label: "Copy Command", value: "copy" }, { label: "Not Now", value: "" }], "");
  if (choice) await navigator.clipboard.writeText(command);
}

// The folder

function showSidebar(shown: boolean) {
  $("#sidebar").hidden = $("#resize").hidden = !shown;
  if (shown) tree?.focus();
  else current?.viewer?.view.focus();
  offer();
}

const tree = folder === null ? null : new Tree({
  parent: $("#sidebar"),
  list: app.list,
  onOpen: (path, change) => void navigate({ path }, change),
});

async function readChanges() {
  const found = await app.changes();
  changes = found ?? [];
  tree!.setChanges(changes);
  $("#filter").hidden = !found;
  const count = Object.assign(document.createElement("span"), { className: "count", textContent: String(changes.length) });
  $("#changed").replaceChildren("Changed", ...(changes.length ? [" ", count] : []));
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
  press("#all", !onlyChanged);
  press("#changed", onlyChanged);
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
    code: true,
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

$("#message").textContent = begin.message ?? "Have a look, and say when you are done.";
$("#about").textContent = written(begin.file?.path ?? folder ?? "");
$("#told").hidden = !begin.file?.env;
$("#wrap").onclick = () => (settings.wrap = !settings.wrap);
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
$("#update").onclick = () => void update().catch((error) => notify(String(error)));
$("#done").onclick = done;
const cancel = () =>
  current?.viewer?.dirty
    ? exclusively(async () => {
        const choice = await ask<boolean>("Cancel the request and discard your unsaved changes?", "Changes you already saved are kept.", [
          { label: "Keep Editing", value: false },
          { label: "Discard Changes", value: true, destructive: true },
        ], false);
        if (choice) await app.finish(true);
      })
    : close(true);
$("#cancel").onclick = cancel;
$("#all").onclick = () => filter(false);
$("#changed").onclick = () => filter(true);
$("#resize").onpointerdown = resizeSidebar;
main.addEventListener("click", followLink);

/** Everything there is to do here: its name now, or null when it cannot be done, and how. */
const commands: Record<string, [title: () => string | null, run: () => void]> = {
  openFile: [() => "Open File…", () => void app.choose(false)],
  openFolder: [() => "Open Folder…", () => void app.choose(true)],
  close: [() => "Close", () => void close(false)],
  save: [() => current?.viewer ? "Save" : null, saveNow],
  finish: [() => isRequest ? "Finish Request" : null, () => $("#done").click()],
  cancel: [() => isRequest ? "Cancel Request" : null, cancel],
  undo: [() => "Undo", () => history("undo")],
  redo: [() => "Redo", () => history("redo")],
  copyReference: [() => current ? "Copy Reference" : null, () => void copyReference().catch((error) => notify(String(error)))],
  find: [() => current?.viewer ? "Find…" : null, () => void setPreview(false).then(() => current?.viewer?.run("find"))],
  findNext: [() => current?.viewer ? "Find Next" : null, () => current?.viewer?.run("findNext")],
  findPrevious: [() => current?.viewer ? "Find Previous" : null, () => current?.viewer?.run("findPrevious")],
  edit: [() => current?.viewer ? (current.viewer.editing ? "Stop Editing" : "Edit File") : null, () => $("#edit").click()],
  sidebar: [() => tree ? ($("#sidebar").hidden ? "Show Sidebar" : "Hide Sidebar") : null, () => showSidebar(!!$("#sidebar").hidden)],
  changes: [() => $("#diff").hidden ? null : current?.showChanges ? "Hide Changes" : "Show Changes", () => $("#diff").click()],
  preview: [() => $("#preview").hidden ? null : current?.preview ? "Hide Preview" : "Show Preview", () => $("#preview").click()],
  values: [() => $("#reveal").hidden ? null : revealed ? "Hide Values" : "Show Values", () => $("#reveal").click()],
  wrap: [() => settings.wrap ? "Don’t Wrap Lines" : "Wrap Lines", () => (settings.wrap = !settings.wrap)],
  actualSize: [() => "Actual Size", () => (settings.fontSize = 13)],
  zoomIn: [() => "Zoom In", () => settings.fontSize++],
  zoomOut: [() => "Zoom Out", () => settings.fontSize--],
  back: [() => back.length ? "Back" : null, () => go(back, forward)],
  forward: [() => forward.length ? "Forward" : null, () => go(forward, back)],
  findFile: [() => tree ? "Find File…" : null, findFile],
  searchFolder: [() => tree ? "Search in Folder…" : null, searchFolder],
};

/** The menu bar on macOS has these too, but it only gets the keys that the page leaves alone. */
const shortcuts: Record<string, string> = {
  o: "openFile", O: "openFolder", w: "close", ...(!isMac && { b: "sidebar" }),
  s: "save", Enter: "finish", C: "copyReference", f: "find", "0": "actualSize", "=": "zoomIn", "+": "zoomIn",
  "-": "zoomOut", "[": "back", "]": "forward", p: "findFile", F: "searchFolder",
};

function run(command: string) {
  const isHistory = command === "undo" || command === "redo";
  if (document.querySelector("dialog") && !isHistory) return;
  const [title, work] = commands[command]!;
  if (title() !== null) work();
}

function history(command: "undo" | "redo") {
  // Search fields keep their own history.
  if (document.activeElement instanceof HTMLInputElement) document.execCommand(command);
  else current?.viewer?.run(command);
}

window.addEventListener("keydown", (event) => {
  if (event.key === "Tab") document.documentElement.toggleAttribute("data-tabbing", true);
  if (document.querySelector("dialog")) return;
  const typing = (event.target as Element).closest("input, [contenteditable=true]");
  if (isCommand(event)) {
    // Caps Lock changes the letter too, so go by Shift.
    const key = event.key.length > 1 ? event.key : event.shiftKey ? event.key.toUpperCase() : event.key.toLowerCase();
    const command = shortcuts[key];
    if (!command) return;
    event.preventDefault();
    event.stopPropagation();
    run(command);
  } else if (!isMac && event.altKey && /^Arrow(Left|Right)$/.test(event.key)) {
    event.preventDefault();
    run(event.key === "ArrowLeft" ? "back" : "forward");
  } else if (event.altKey && event.code === "KeyZ") {
    event.preventDefault();
    settings.wrap = !settings.wrap;
  } else if (event.key === "e" && !typing && !event.altKey && !event.ctrlKey && !event.metaKey) {
    event.preventDefault();
    void startEditing();
  } else if (event.key === "Escape" && current?.viewer && !main.querySelector(".cm-search")) {
    // While searching, it closes the search.
    current.viewer.editing = false;
  }
}, { capture: true });

settings.onChange = () => {
  if (current?.viewer) current.viewer.wrap = settings.wrap;
  render();
};

if (begin.file) {
  show(begin.file, begin.file.path, begin.line);
  goTo(begin);
  if (!current!.viewer?.editing) current!.viewer?.view.focus();
} else if (tree) {
  showSidebar(true);
  await tree.refresh([""]);
  tree.focus();
  void refreshChanges();
  const hint = document.createElement("p");
  hint.className = "hint";
  for (const [keys, what] of [[shortcut("P"), "Find File"], [shortcut("F", true), "Search in Folder"]]) {
    const line = document.createElement("span");
    line.append(Object.assign(document.createElement("kbd"), { textContent: keys }), what!);
    hint.append(line);
  }
  main.append(hint);
} else {
  const hint = document.createElement("p");
  hint.className = "hint";
  hint.textContent = "Open something to look at, or drop it here.";
  const buttons = [true, false].map((isFolder) => {
    const button = Object.assign(document.createElement("button"), { textContent: isFolder ? "Open Folder…" : "Open File…" });
    button.onclick = () => void app.choose(isFolder);
    return button;
  });
  buttons[0]!.className = "primary";
  const row = Object.assign(document.createElement("div"), { className: "pv-buttons" });
  row.append(...buttons);
  const install = Object.assign(document.createElement("button"), { className: "quiet", textContent: "Install Terminal Command…", hidden: true });
  const check = () => void app.commandMissing().then((missing) => (install.hidden = !missing));
  install.onclick = () => void app.installCommand().then(check);
  check();
  hint.append(row, install);
  main.append(hint);
}
render();

window.addEventListener("pointerdown", () => document.documentElement.toggleAttribute("data-tabbing", false));
window.addEventListener("blur", () => document.documentElement.toggleAttribute("data-inactive", true));
window.addEventListener("focus", () => document.documentElement.toggleAttribute("data-inactive", false));
window.addEventListener("resize", () =>
  void app.isFullscreen().then((is) => document.documentElement.toggleAttribute("data-fullscreen", is)));

await app.on("command", run);
await app.on("close", () => void close(false));
await app.on("goto", goTo);
await app.on("update", offerUpdate);
void app.newerVersion().then(offerUpdate);
await app.on("disk", (disk) => {
  if (busy) waiting = disk;
  else void exclusively(() => diskChanged(disk));
});
const withdrawn = () => {
  if (!current?.viewer?.dirty && !busy) return void app.finish(true);
  isRequest = false;
  notify("The request was withdrawn. Your unsaved changes are still here.");
  render();
};
await app.on("withdrawn", withdrawn);
if (tree) {
  await app.on("folders", ({ folders }) => void tree.refresh(folders));
  await app.on("changed", () => void refreshChanges());
  window.addEventListener("focus", () => void refreshChanges());
}
if (await app.ready()) withdrawn();
document.documentElement.dataset.ready = "";
