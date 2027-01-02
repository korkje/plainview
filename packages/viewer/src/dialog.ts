import { isCommand, isWindows } from "./platform";

export interface Choice<T> {
  label: string;
  value: T;
  /** Loses something, and was not directly asked for. */
  destructive?: boolean;
}

/** Shows a modal question. The first choice is the default, and Escape gives `escape`. */
export function ask<T>(title: string, body: string | Node, choices: Choice<T>[], escape: T): Promise<T> {
  return new Promise((resolve) => {
    const dialog = document.createElement("dialog");
    const heading = document.createElement("h2");
    heading.textContent = title;
    dialog.setAttribute("aria-label", title);
    const buttons = document.createElement("div");
    buttons.className = "pv-buttons";
    const finish = (value: T) => {
      dialog.remove();
      resolve(value);
    };
    choices.forEach(({ label, value, destructive }, i) => {
      const button = document.createElement("button");
      button.textContent = label;
      button.autofocus = i === 0;
      button.className = i === 0 ? "primary" : destructive ? "filled destructive" : "filled";
      button.onclick = () => finish(value);
      // The main choice comes first on Windows, and last elsewhere.
      if (isWindows) buttons.append(button);
      else buttons.prepend(button);
    });
    dialog.onkeydown = (event) => {
      if (isCommand(event) && event.key === ".") finish(escape);
    };
    dialog.oncancel = (event) => {
      event.preventDefault();
      finish(escape);
    };
    const content = document.createElement("div");
    content.append(body);
    if (typeof body === "string") {
      content.id = "pv-question";
      dialog.setAttribute("aria-describedby", content.id);
    }
    dialog.append(heading, content, buttons);
    document.body.append(dialog);
    dialog.showModal();
  });
}
