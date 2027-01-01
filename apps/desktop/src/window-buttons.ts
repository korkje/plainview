import { isWindows } from "@plainview/viewer";
import * as app from "./app";

const icon = (path: string, name = "") => `<svg class="${name}" viewBox="0 0 10 10" aria-hidden="true"><path d="${path}"/></svg>`;
const SQUARE = icon("M.5 .5h9v9h-9z", "full");
const SQUARES = icon("M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2", "restore");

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
      button.title = button.ariaLabel = title;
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
    if (button) button.title = button.ariaLabel = is ? "Restore" : "Maximize";
  });
  window.addEventListener("resize", check);
  check();
  return left.length && left.length * 30 + 7;
}
