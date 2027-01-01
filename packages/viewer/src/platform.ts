/** What differs between systems is how keys are named and where buttons go. */
export const isMac = /Mac/.test(navigator.userAgent);
export const isWindows = /Windows/.test(navigator.userAgent);

/** Names a shortcut as the system does: `⇧⌘F` or `Ctrl+Shift+F`. */
export const shortcut = (key: string, shift = false) =>
  isMac ? `${shift ? "⇧" : ""}⌘${key}` : `Ctrl+${shift ? "Shift+" : ""}${key}`;

/** Whether the system's own shortcut key is down, and not one that means something else. */
export const isCommand = ({ metaKey, ctrlKey, altKey }: KeyboardEvent) =>
  !altKey && (isMac ? metaKey && !ctrlKey : ctrlKey && !metaKey);
