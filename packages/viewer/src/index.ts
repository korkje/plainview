export { ask, type Choice } from "./dialog";
export { openPalette, type Item, type PaletteOptions } from "./palette";
export { isCommand, isMac, isWindows, shortcut } from "./platform";
export { Tree, type Change, type Entry, type TreeOptions } from "./tree";
export { Viewer, type ViewerOptions } from "./viewer";

/** Loaded on demand, because most files are not Markdown. */
export const loadMarkdown = () => import("./markdown");
