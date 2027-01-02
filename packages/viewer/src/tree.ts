export interface Entry {
  name: string;
  folder: boolean;
  ignored: boolean;
}

export interface Change {
  path: string;
  kind: "added" | "modified" | "deleted";
}

export interface TreeOptions {
  parent: HTMLElement;
  /** Lists one folder. The path of the root is empty. */
  list: (path: string) => Promise<Entry[]>;
  onOpen: (path: string, change?: Change) => void;
}

interface Row {
  path: string;
  name: string;
  /** Shown after the name, in the list of changes. */
  detail?: string;
  depth: number;
  /** Counted from 1 among the rows of the same folder. */
  position: number;
  siblings: number;
  folder: boolean;
  ignored: boolean;
  change?: Change;
}

const ROW = 26;
const MARKS = { added: "A", modified: "M", deleted: "D" };
const join = (folder: string, name: string) => (folder ? `${folder}/${name}` : name);
const parentOf = (path: string) => path.slice(0, Math.max(path.lastIndexOf("/"), 0));

/** A file tree that reads folders when they open and only draws the rows in view. */
export class Tree {
  private readonly dom = document.createElement("div");
  private readonly space = document.createElement("div");
  private readonly children = new Map<string, Entry[]>();
  private readonly expanded = new Set<string>([""]);
  private changes = new Map<string, Change>();
  private changedFolders = new Set<string>();
  private changedOnly = false;
  private rows: Row[] = [];
  private active = "";
  private current = "";

  constructor(private readonly options: TreeOptions) {
    this.dom.className = "pv-tree";
    this.dom.tabIndex = 0;
    this.dom.setAttribute("role", "tree");
    this.dom.setAttribute("aria-label", "Files");
    // WebKit takes it for a tree only if nothing else comes between it and its rows.
    this.space.setAttribute("role", "group");
    this.dom.append(this.space);
    options.parent.append(this.dom);
    this.dom.addEventListener("scroll", () => this.draw(), { passive: true });
    this.dom.addEventListener("keydown", (event) => this.key(event));
    this.dom.addEventListener("click", (event) => {
      const row = this.rows[Number((event.target as Element).closest<HTMLElement>(".pv-row")?.dataset.index ?? -1)];
      if (!row) return;
      this.active = row.path;
      this.activate(row);
    });
    new ResizeObserver(() => this.draw()).observe(this.dom);
  }

  /** Reads the given folders again if they have been read. */
  async refresh(folders: Iterable<string>) {
    const known = [...new Set(folders)].filter((f) => f === "" || this.children.has(f));
    await Promise.all(known.map((f) => this.read(f)));
    this.update();
  }

  private async read(folder: string) {
    try {
      const entries = await this.options.list(folder);
      // What is inside an ignored folder is ignored too.
      const ignored = this.isIgnored(folder);
      this.children.set(folder, ignored ? entries.map((e) => ({ ...e, ignored: true })) : entries);
    } catch {
      // It was deleted, or cannot be read.
      this.children.delete(folder);
      if (folder) this.expanded.delete(folder);
    }
  }

  private isIgnored(path: string): boolean {
    if (!path) return false;
    const name = path.slice(path.lastIndexOf("/") + 1);
    return this.children.get(parentOf(path))?.find((e) => e.name === name)?.ignored ?? false;
  }

  setChanges(changes: Change[]) {
    this.changes = new Map(changes.map((c) => [c.path, c]));
    this.changedFolders = new Set();
    for (const { path } of changes) {
      for (let folder = parentOf(path); folder; folder = parentOf(folder)) this.changedFolders.add(folder);
    }
    this.update();
  }

  set onlyChanged(value: boolean) {
    this.changedOnly = value;
    this.update();
  }

  get onlyChanged() {
    return this.changedOnly;
  }

  /** Marks a file as open, and opens the folders around it. */
  async reveal(path: string) {
    this.current = this.active = path;
    const folders: string[] = [];
    for (let folder = parentOf(path); folder; folder = parentOf(folder)) folders.unshift(folder);
    for (const folder of folders) {
      if (!this.children.has(folder)) await this.read(folder);
      this.expanded.add(folder);
    }
    this.update();
    this.scrollToActive();
  }

  focus() {
    this.dom.focus();
  }

  private async activate(row: Row) {
    if (!row.folder) {
      this.update();
      return this.options.onOpen(row.path, row.change);
    }
    if (this.expanded.has(row.path)) {
      this.expanded.delete(row.path);
    } else {
      // Read it again, in case it changed while it was closed.
      await this.read(row.path);
      if (this.children.has(row.path)) this.expanded.add(row.path);
    }
    this.update();
  }

  private update() {
    this.rows = [];
    if (this.changedOnly) {
      let position = 0;
      for (const change of this.changes.values()) {
        const name = change.path.slice(change.path.lastIndexOf("/") + 1);
        this.rows.push({
          path: change.path, name, detail: parentOf(change.path), depth: 0, folder: false, ignored: false, change,
          position: ++position, siblings: this.changes.size,
        });
      }
    } else {
      this.add("", 0);
    }
    this.space.style.height = `${this.rows.length * ROW}px`;
    this.draw();
  }

  private add(folder: string, depth: number) {
    const entries = this.children.get(folder) ?? [];
    let position = 0;
    for (const entry of entries) {
      const path = join(folder, entry.name);
      this.rows.push({ ...entry, path, depth, change: this.changes.get(path), position: ++position, siblings: entries.length });
      if (entry.folder && this.expanded.has(path)) this.add(path, depth + 1);
    }
  }

  private draw() {
    const first = Math.max(0, Math.floor(this.dom.scrollTop / ROW) - 5);
    const last = Math.min(this.rows.length, Math.ceil((this.dom.scrollTop + this.dom.clientHeight) / ROW) + 5);
    const drawn: HTMLElement[] = [];
    for (let i = first; i < last; i++) drawn.push(this.drawRow(this.rows[i]!, i));
    this.space.replaceChildren(...drawn);
    const active = this.rows.findIndex((r) => r.path === this.active);
    if (active >= first && active < last) this.dom.setAttribute("aria-activedescendant", `pv-row-${active}`);
    else this.dom.removeAttribute("aria-activedescendant");
  }

  private drawRow(row: Row, index: number): HTMLElement {
    const dom = document.createElement("div");
    const open = this.expanded.has(row.path);
    dom.id = `pv-row-${index}`;
    dom.className = "pv-row";
    dom.dataset.index = String(index);
    dom.title = row.path;
    dom.style.top = `${index * ROW}px`;
    dom.style.paddingLeft = `${6 + row.depth * 14}px`;
    dom.setAttribute("role", "treeitem");
    dom.setAttribute("aria-level", String(row.depth + 1));
    // Not all rows are in the page, so they cannot be counted there.
    dom.setAttribute("aria-posinset", String(row.position));
    dom.setAttribute("aria-setsize", String(row.siblings));
    dom.setAttribute("aria-selected", String(row.path === this.current));
    if (row.folder) dom.setAttribute("aria-expanded", String(open));
    dom.classList.toggle("folder", row.folder);
    dom.classList.toggle("ignored", row.ignored);
    dom.classList.toggle("active", row.path === this.active);
    const containsChanges = !row.change && row.folder && this.changedFolders.has(row.path);
    if (row.change) dom.classList.add(row.change.kind);
    else if (containsChanges) dom.classList.add("contains-changes");
    const said = [row.name, row.change?.kind ?? (containsChanges && "contains changes"), row.detail];
    dom.setAttribute("aria-label", said.filter(Boolean).join(", "));
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = row.name;
    dom.append(name);
    if (row.detail) dom.append(Object.assign(document.createElement("small"), { textContent: row.detail }));
    if (row.change) {
      dom.append(Object.assign(document.createElement("b"), { textContent: MARKS[row.change.kind] }));
    }
    return dom;
  }

  private scrollToActive() {
    const top = this.rows.findIndex((r) => r.path === this.active) * ROW;
    if (top < 0) return;
    const { scrollTop, clientHeight } = this.dom;
    if (top < scrollTop) this.dom.scrollTop = top;
    else if (top + ROW > scrollTop + clientHeight) this.dom.scrollTop = top + ROW - clientHeight;
  }

  private key(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const index = this.rows.findIndex((r) => r.path === this.active);
    const row = this.rows[index];
    const open = row?.folder && this.expanded.has(row.path);
    let next = index;
    if (event.key === "ArrowDown") next = Math.min(index + 1, this.rows.length - 1);
    else if (event.key === "ArrowUp") next = Math.max(index - 1, 0);
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = this.rows.length - 1;
    else if (event.key === "ArrowRight" && open) next = Math.min(index + 1, this.rows.length - 1);
    else if (event.key === "ArrowLeft" && row && !open) {
      next = Math.max(this.rows.findIndex((r) => r.path === parentOf(row.path)), 0);
    } else if (row && (event.key === "Enter" || (row.folder && /^Arrow(Left|Right)$/.test(event.key)))) {
      event.preventDefault();
      return void this.activate(row);
    } else return;
    event.preventDefault();
    this.active = this.rows[next]?.path ?? "";
    this.scrollToActive();
    this.draw();
  }
}
