import { StateEffect, StateField, type EditorState, type Extension, type Range } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import { parseEnv, type EnvEntry } from "./env";

/** Always the same length, so it says nothing about the value. */
const MASK = "••••••••";

const reveal = StateEffect.define<number>();
export const revealAll = StateEffect.define<boolean>();

class Mask extends WidgetType {
  constructor(readonly anchor: number, readonly key: string | null) {
    super();
  }
  override eq(other: Mask) {
    return other.anchor === this.anchor && other.key === this.key;
  }
  toDOM(view: EditorView) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "pv-mask";
    button.textContent = MASK;
    button.title = "Show value";
    button.setAttribute("aria-label", this.key === null ? "Show hidden value" : `Show value of ${this.key}`);
    // The editor would move the cursor first.
    button.onmousedown = (event) => event.preventDefault();
    button.onclick = () => {
      const at = view.posAtDOM(button);
      view.dispatch({
        effects: reveal.of(this.anchor),
        selection: view.state.readOnly ? undefined : { anchor: at },
      });
      view.focus();
    };
    return button;
  }
  override ignoreEvent() {
    return true;
  }
}

const keyMark = Decoration.mark({ class: "pv-key" });
const commentMark = Decoration.mark({ class: "pv-comment" });

interface MaskState {
  entries: EnvEntry[];
  /** Starts of the entries the user has revealed. */
  shown: number[];
  all: boolean;
  /** The entry being edited, which is not masked. */
  editing: EnvEntry | undefined;
  decorations: DecorationSet;
}

function editedEntry(state: EditorState, entries: EnvEntry[]) {
  const { head } = state.selection.main;
  return state.readOnly ? undefined : entries.find((e) => head >= e.valueFrom && head <= e.valueTo);
}

function decorate(state: EditorState, { entries, shown, all, editing }: Omit<MaskState, "decorations">) {
  const ranges: Range<Decoration>[] = [];
  for (const entry of entries) {
    if (entry.key !== null && !entry.commented) {
      const at = state.sliceDoc(entry.from, entry.valueFrom).indexOf(entry.key);
      ranges.push(keyMark.range(entry.from + at, entry.from + at + entry.key.length));
    }
    if (all || entry === editing || shown.includes(entry.from)) continue;
    // One mask per line, because a mask cannot hide line breaks.
    for (let pos = entry.valueFrom; pos <= entry.valueTo; ) {
      const line = state.doc.lineAt(pos);
      const to = Math.min(line.to, entry.valueTo);
      if (to > pos) ranges.push(Decoration.replace({ widget: new Mask(entry.from, entry.key) }).range(pos, to));
      pos = line.to + 1;
    }
  }
  let next = 0;
  let pos = 0;
  for (const text of state.doc.iterLines()) {
    // A line that starts inside a value is part of it, whatever it looks like.
    while (next < entries.length && (entries[next]!.commented || entries[next]!.valueTo < pos)) next++;
    const inValue = next < entries.length && entries[next]!.from < pos;
    if (!inValue && /^\s*#/.test(text)) ranges.push(commentMark.range(pos, pos + text.length));
    pos += text.length + 1;
  }
  return Decoration.set(ranges, true);
}

const field = StateField.define<MaskState>({
  create(state) {
    const entries = parseEnv(state.doc.toString());
    const base = { entries, shown: [], all: false, editing: editedEntry(state, entries) };
    return { ...base, decorations: decorate(state, base) };
  },
  update(old, tr) {
    let { entries, shown, all } = old;
    if (tr.docChanged) {
      entries = parseEnv(tr.newDoc.toString());
      if (shown.length) {
        const starts = new Set(entries.map((e) => e.from));
        shown = shown.map((pos) => tr.changes.mapPos(pos, 1)).filter((pos) => starts.has(pos));
      }
    }
    for (const effect of tr.effects) {
      if (effect.is(reveal)) shown = [...shown, effect.value];
      if (effect.is(revealAll)) [all, shown] = [effect.value, []];
    }
    const editing = editedEntry(tr.state, entries);
    if (entries === old.entries && shown === old.shown && all === old.all && editing === old.editing) return old;
    const base = { entries, shown, all, editing };
    return { ...base, decorations: decorate(tr.state, base) };
  },
  provide: (f) => EditorView.decorations.from(f, (value) => value.decorations),
});

/** The text with every hidden value in it replaced, or null if there is none. */
function redacted(state: EditorState, from: number, to: number): string | null {
  const parts: string[] = [];
  let at = from;
  state.field(field, false)?.decorations.between(from, to, (start, end, { spec }) => {
    if (!(spec.widget instanceof Mask) || start >= to || end <= from) return;
    parts.push(state.sliceDoc(at, Math.max(start, from)), MASK);
    at = end;
  });
  return parts.length ? [...parts, state.sliceDoc(Math.min(at, to), to)].join("") : null;
}

export const hides = (state: EditorState, from: number, to: number) => redacted(state, from, to) !== null;

/** Copying takes what is shown. Cutting still moves the real text, or moving a line would destroy it. */
const copying = EditorView.domEventHandlers({
  copy(event, { state }) {
    let { from, to } = state.selection.main;
    if (from === to) ({ from, to } = state.doc.lineAt(from));
    const text = redacted(state, from, to);
    if (text === null || !event.clipboardData) return false;
    event.clipboardData.setData("text/plain", text);
    event.preventDefault();
    return true;
  },
  dragstart(event, { state }) {
    const { from, to } = state.selection.main;
    if (!hides(state, from, to)) return false;
    event.preventDefault();
    return true;
  },
});

export const envMask: Extension = [field, copying];
