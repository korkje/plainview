export interface Choice<T> {
  label: string;
  value: T;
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
    choices.forEach(({ label, value }, i) => {
      const button = document.createElement("button");
      button.textContent = label;
      button.autofocus = i === 0;
      if (i === 0) button.className = "primary";
      button.onclick = () => finish(value);
      buttons.append(button);
    });
    dialog.oncancel = (event) => {
      event.preventDefault();
      finish(escape);
    };
    const content = document.createElement("div");
    content.append(body);
    dialog.append(heading, content, buttons);
    document.body.append(dialog);
    dialog.showModal();
  });
}
