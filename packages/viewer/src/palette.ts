export interface Item {
  label: string;
  detail?: string;
}

export interface PaletteOptions<T extends Item> {
  placeholder: string;
  initial?: string;
  /** Whether the labels are lines from a file. */
  code?: boolean;
  /** Returns null if the answer is no longer wanted. */
  query: (text: string) => Promise<{ items: T[]; note?: string } | null>;
  onPick: (item: T) => void;
}

let close: (() => void) | null = null;

/** A search box over the page, with results to choose from. */
export function openPalette<T extends Item>({ placeholder, initial, code, query, onPick }: PaletteOptions<T>) {
  close?.();
  const dialog = document.createElement("dialog");
  dialog.className = code ? "pv-palette code" : "pv-palette";
  dialog.setAttribute("aria-label", placeholder);
  const input = document.createElement("input");
  input.placeholder = placeholder;
  input.value = initial ?? "";
  input.spellcheck = false;
  input.autocapitalize = "off";
  input.setAttribute("autocorrect", "off");
  input.setAttribute("role", "combobox");
  input.setAttribute("aria-label", placeholder);
  input.setAttribute("aria-controls", "pv-results");
  const list = document.createElement("div");
  list.id = "pv-results";
  list.setAttribute("role", "listbox");
  list.setAttribute("aria-label", "Results");
  const note = document.createElement("p");
  note.setAttribute("role", "status");
  dialog.append(input, list, note);

  let items: T[] = [];
  let selected = 0;
  let latest = 0;
  close = () => {
    close = null;
    latest = -1;
    dialog.remove();
  };
  const pick = () => {
    const item = items[selected];
    if (!item) return;
    close?.();
    onPick(item);
  };
  const select = (index: number) => {
    list.children[selected]?.setAttribute("aria-selected", "false");
    selected = Math.min(Math.max(index, 0), items.length - 1);
    const row = list.children[selected];
    row?.setAttribute("aria-selected", "true");
    row?.scrollIntoView({ block: "nearest" });
    input.setAttribute("aria-expanded", String(!!row));
    if (row) input.setAttribute("aria-activedescendant", row.id);
    else input.removeAttribute("aria-activedescendant");
  };
  const update = async () => {
    const mine = ++latest;
    let found;
    try {
      found = await query(input.value);
    } catch (error) {
      found = { items: [], note: String(error) };
    }
    if (!found || mine !== latest) return;
    items = found.items;
    note.textContent = found.note ?? "";
    list.replaceChildren(
      ...items.map((item, i) => {
        const row = document.createElement("div");
        row.id = `pv-result-${i}`;
        row.setAttribute("role", "option");
        row.append(Object.assign(document.createElement("span"), { textContent: item.label }));
        if (item.detail) row.append(Object.assign(document.createElement("small"), { textContent: item.detail }));
        row.onclick = () => {
          selected = i;
          pick();
        };
        return row;
      }),
    );
    selected = 0;
    select(0);
  };
  input.oninput = update;
  input.onkeydown = (event) => {
    if (event.key === "ArrowDown") select(selected + 1);
    else if (event.key === "ArrowUp") select(selected - 1);
    else if (event.key === "Enter" && !event.isComposing) pick();
    else return;
    event.preventDefault();
  };
  dialog.oncancel = () => close?.();
  dialog.onclick = (event) => {
    if (event.target === dialog) close?.();
  };
  document.body.append(dialog);
  dialog.showModal();
  input.select();
  void update();
}
