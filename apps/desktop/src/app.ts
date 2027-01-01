// The commands and events shared with `src-tauri/src/main.rs`.
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

export interface Document {
  text: string;
  version: string;
  exists: boolean;
  problem: string | null;
}

export interface Start {
  path: string;
  env: boolean;
  document: Document;
  line: number | null;
  focus: string | null;
  message: string | null;
  request: boolean;
}

export type SaveResult = { kind: "saved"; version: string } | { kind: "conflict"; disk: Document };

export const start = () => invoke<Start>("start");
export const save = (text: string, overwrite: string | null) => invoke<SaveResult>("save", { text, overwrite });
export const accept = (version: string) => invoke<boolean>("accept", { version });
/** Ends the request, if there is one, and closes the window. */
export const finish = (cancelled: boolean) => invoke<void>("finish", { cancelled });
export const keepOpen = () => invoke<void>("keep_open");

interface Events {
  disk: Document;
  close: null;
  withdrawn: null;
  goto: { line: number | null; focus: string | null };
}

export const on = <K extends keyof Events>(event: K, handler: (payload: Events[K]) => void) =>
  getCurrentWebviewWindow().listen<Events[K]>(event, ({ payload }) => handler(payload));
