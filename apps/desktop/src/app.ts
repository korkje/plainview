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

export const start = () => invoke<Start>("start");
/** Opens a file in the folder. All other paths below are also relative to it. */
export const openFile = (path: string) => invoke<FileView>("open_file", { path });
export const image = () => invoke<ArrayBuffer>("image");
export const list = (path: string) => invoke<Entry[]>("list", { path });
export const index = () => invoke<void>("index");
export const find = (query: string) => invoke<string[]>("find", { query });
/** Null if a newer search has started. */
export const search = (query: string) => invoke<{ matches: Match[]; more: boolean } | null>("search", { query });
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
export const keepOpen = () => invoke<void>("keep_open");

interface Events {
  disk: Document;
  /** Something changed that may matter to Git. */
  changed: null;
  folders: { folders: string[] };
  close: null;
  withdrawn: null;
  goto: { line: number | null; focus: string | null };
}

export const on = <K extends keyof Events>(event: K, handler: (payload: Events[K]) => void) =>
  getCurrentWebviewWindow().listen<Events[K]>(event, ({ payload }) => handler(payload));
