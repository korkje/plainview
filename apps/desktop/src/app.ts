// The commands and events shared with `src-tauri/src/main.rs`.
import type { Change, Entry } from "@plainview/viewer";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

export interface Document {
  text: string;
  version: string;
  exists: boolean;
  problem: string | null;
}

export interface FileView {
  path: string;
  env: boolean;
  /** Null for an image. */
  document: Document | null;
}

export interface Match {
  path: string;
  line: number;
  text: string;
}

export interface Start {
  folder: string | null;
  file: FileView | null;
  line: number | null;
  focus: string | null;
  message: string | null;
  request: boolean;
}

export type SaveResult = { kind: "saved"; version: string } | { kind: "conflict"; disk: Document };

const tryStart = () => invoke<Start | null>("start");

/** Waits until there is something to show, because windows are made ahead of time. */
export async function start(): Promise<Start> {
  const begun = new Promise<void>((resolve) => void on("begin", () => resolve()).then(async () => {
    if (await tryStart()) resolve();
  }));
  const ready = await tryStart();
  if (ready) return ready;
  await begun;
  return (await tryStart())!;
}
/** Call when listening to events. Gives true if the request was withdrawn by then. */
export const ready = () => invoke<boolean>("ready");
/** Opens a file in the folder. All other paths below are also relative to it. */
export const openFile = (path: string) => invoke<FileView>("open_file", { path });
export const image = () => invoke<ArrayBuffer>("image");
export const list = (path: string) => invoke<Entry[]>("list", { path });
export const index = () => invoke<void>("index");
export const find = (query: string) => invoke<string[]>("find", { query });
/** Gives null if a newer search has started. */
let searches = 0;
export const search = (query: string) => invoke<{ matches: Match[]; more: boolean } | null>("search", { query, number: ++searches });
/** Null outside a Git repository. */
export const changes = () => invoke<Change[] | null>("changes");
export const committed = (path: string) => invoke<string | null>("committed", { path });
export const openLink = (url: string) => invoke<void>("open_link", { url });
/** Asks the user for files or folders to open. */
export const choose = (folder: boolean) => invoke<void>("choose", { folder });
export const save = (text: string, overwrite: string | null) => invoke<SaveResult>("save", { text, overwrite });
export const accept = (version: string) => invoke<boolean>("accept", { version });
/** Ends the request, if there is one, and closes the window. */
export const finish = (cancelled: boolean) => invoke<void>("finish", { cancelled });
/** Tells the app, so that quitting asks first. */
export const setUnsaved = (unsaved: boolean) => invoke<void>("set_unsaved", { unsaved });
/** Gives the menu bar the name of each command that can be used now. */
export const setMenu = (titles: Record<string, string>) => invoke<void>("set_menu", { titles });
/** Whether the terminal does not know the command yet. */
export const commandMissing = () => invoke<boolean>("command_missing");
/** Asks what to install, and returns when that is done or declined. */
export const installCommand = () => invoke<void>("install_command");
/** Opens the menu at the pointer, where there is no menu bar. */
export const showMenu = () => invoke<void>("show_menu");
/**
 * Either the middle of the system's window buttons from the top and their end from the left, because they
 * lie over the page, or which ones the page should draw: `close:minimize,maximize`.
 */
export const windowButtons = () =>
  invoke<{ over: [middle: number, end: number] } | { draw: string } | null>("window_buttons");
export const isFullscreen = () => getCurrentWebviewWindow().isFullscreen();
export const isMaximized = () => getCurrentWebviewWindow().isMaximized();
export const startDragging = () => getCurrentWebviewWindow().startDragging();
export const minimize = () => getCurrentWebviewWindow().minimize();
export const toggleMaximize = () => getCurrentWebviewWindow().toggleMaximize();
/** Tells Windows where the page draws this button, in pixels of the screen, or that it does not. */
export const maximizeButton = (place: [x: number, y: number, width: number, height: number] | null) =>
  invoke<void>("maximize_button", { place });
/** The newer version, if one has been found. */
export const newerVersion = () => invoke<string | null>("newer_version");
/** Installs it, which closes all windows and opens them again. Gives the command to run if the app can't. */
export const update = () => invoke<string | null>("update");
export const keepOpen = () => invoke<void>("keep_open");

interface Events {
  begin: null;
  disk: Document;
  /** Something changed that may matter to Git. */
  changed: null;
  folders: { folders: string[] };
  close: null;
  /** Chosen in the menu bar. */
  command: string;
  withdrawn: null;
  /** A newer version was found, or the last one turned out not to be wanted. */
  update: string | null;
  /** How the maximize button looks on Windows, which keeps the mouse from the page there. */
  maximize: "" | "hovered" | "pressed";
  goto: { line: number | null; focus: string | null };
}

export const on = <K extends keyof Events>(event: K, handler: (payload: Events[K]) => void) =>
  getCurrentWebviewWindow().listen<Events[K]>(event, ({ payload }) => handler(payload));
