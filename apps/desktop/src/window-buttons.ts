import { isWindows } from "@plainview/viewer";
import * as app from "./app";

const icon = (path: string, name = "") => `<svg class="${name}" viewBox="0 0 10 10" aria-hidden="true"><path d="${path}"/></svg>`;
const SQUARE = icon("M.5 .5h9v9h-9z", "full");
const SQUARES = icon("M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2", "restore");

function label(button: HTMLElement, name: string) {
  button.ariaLabel = name;
  // Linux desktops have no tooltips here, and one would stay behind when the window changes size.
  if (isWindows) button.title = name;
}

/**
 * Tauri starts to move the window as soon as the button is down. On Linux that can
 * come after a quick tap has ended, and then the window sticks to the pointer. So
 * this waits for the pointer to move, as GTK does.
 */
function dragByMoving() {
  let from: MouseEvent | null = null;
  window.addEventListener("mousedown", (event) => {
    const target = event.target as Element;
    if (event.button !== 0 || !target.closest(".titlebar") || target.closest("button")) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    from = event.detail === 1 ? event : null;
    if (event.detail === 2) void app.toggleMaximize();
  }, { capture: true });
  window.addEventListener("mousemove", (event) => {
    if (!from || Math.hypot(event.screenX - from.screenX, event.screenY - from.screenY) < 4) return;
    from = null;
    if (event.buttons === 1) void app.startDragging();
  });
  window.addEventListener("mouseup", () => (from = null));
}

/** Windows 11 shows its window layouts over a maximize button, if it knows where that is. */
function letWindowsKnow() {
  const button = document.querySelector<HTMLElement>(".window-buttons .maximize")!;
  const tell = () => {
    const { x, y, width, height } = button.getBoundingClientRect();
    const place = [x, y, width, height].map((n) => Math.round(n * devicePixelRatio)) as [number, number, number, number];
    // Without it, the button still works as the page's own.
    app.maximizeButton(width ? place : null).catch((error) => console.warn(error));
  };
  // The button keeps its size when the window changes, so watch the whole page too.
  const observer = new ResizeObserver(tell);
  observer.observe(button);
  observer.observe(document.documentElement);
  void app.on("maximize", (look) => (button.dataset.look = look));
}

/**
 * Draws the buttons for the window itself, where the system leaves them to the page.
 * `layout` names those on the left, then a colon, then those on the right. Gives
 * where the ones on the left end.
 */
export function drawButtons(layout: string, close: () => void): number {
  const root = document.documentElement;
  root.toggleAttribute(isWindows ? "data-windows" : "data-linux", true);
  const kinds: Record<string, [title: string, icon: string, work: () => void]> = {
    minimize: ["Minimize", icon("M0 5.5h10"), () => void app.minimize()],
    maximize: ["Maximize", SQUARE + SQUARES, () => void app.toggleMaximize()],
    close: ["Close", icon("M.5 .5l9 9M9.5 .5l-9 9"), close],
  };
  const [left = [], right = []] = layout.split(":").map((side) =>
    side.split(",").filter((name) => name in kinds).map((name) => {
      const [title, icons, work] = kinds[name]!;
      const button = document.createElement("button");
      button.className = name;
      label(button, title);
      button.innerHTML = icons;
      button.tabIndex = -1;
      button.onclick = work;
      // The editor stays where the typing goes.
      button.onmousedown = (event) => event.preventDefault();
      return button;
    }));
  for (const [side, buttons] of [["left", left], ["right", right]] as const) {
    if (!buttons.length) continue;
    const group = document.createElement("div");
    group.className = `window-buttons ${side}`;
    group.append(...buttons);
    if (side === "left") document.body.append(group);
    else document.querySelector("header")!.append(group);
  }
  const check = () => void app.isMaximized().then((is) => {
    root.toggleAttribute("data-maximized", is);
    const button = document.querySelector<HTMLElement>(".window-buttons .maximize");
    if (button) label(button, is ? "Restore" : "Maximize");
  });
  if (isWindows) letWindowsKnow();
  else dragByMoving();
  window.addEventListener("resize", check);
  check();
  return left.length && left.length * 30 + 7;
}
