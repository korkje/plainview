import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { Compartment, EditorSelection, EditorState, Text, Transaction, type Extension } from "@codemirror/state";
import { Decoration, EditorView, drawSelection, highlightActiveLine, keymap, lineNumbers } from "@codemirror/view";
import { innerValue, parseEnv } from "./env";
import { envMask, revealAll } from "./mask";

export interface ViewerOptions {
  parent: HTMLElement;
  text: string;
  /** Mask values and allow jumping to a key. */
  env?: boolean;
  /** Mark the lines that do not appear in this other version. */
  compareWith?: string;
  /** Called when editing starts or stops, and when the text or dirty state may have changed. */
  onChange?: () => void;
}

function markDifferent(text: string, other: string): Extension {
  const known = new Set(other.split("\n"));
  const mark = Decoration.line({ class: "pv-differs" });
  const doc = Text.of(text.split("\n"));
  const marks = [];
  for (let n = 1; n <= doc.lines; n++) {
    const line = doc.line(n);
    if (!known.has(line.text)) marks.push(mark.range(line.from));
  }
  return EditorView.decorations.of(Decoration.set(marks));
}

/** Shows text read-only until editing is turned on. Knows nothing about files. */
export class Viewer {
  readonly view: EditorView;
  private readonly mode = new Compartment();
  /** The text as last loaded or saved. */
  private loaded: Text;
  /** `loaded`, plus an entry added by `focusKey` that the user has not touched. */
  private untouched: Text;

  constructor(private readonly options: ViewerOptions) {
    this.view = new EditorView({
      parent: options.parent,
      state: EditorState.create({
        doc: options.text,
        extensions: [
          this.mode.of(this.modeExtension(false)),
          lineNumbers(),
          history(),
          drawSelection(),
          highlightActiveLine(),
          highlightSelectionMatches(),
          search({ top: true }),
          keymap.of([...searchKeymap, ...historyKeymap, ...defaultKeymap]),
          options.env ? envMask : [],
          options.compareWith === undefined ? [] : markDifferent(options.text, options.compareWith),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) options.onChange?.();
          }),
        ],
      }),
    });
    this.loaded = this.untouched = this.view.state.doc;
  }

  private modeExtension(editing: boolean): Extension {
    return [EditorState.readOnly.of(!editing), EditorView.editable.of(editing)];
  }

  get text(): string {
    return this.view.state.doc.toString();
  }

  get editing(): boolean {
    return !this.view.state.readOnly;
  }

  set editing(editing: boolean) {
    if (editing === this.editing) return;
    this.view.dispatch({ effects: this.mode.reconfigure(this.modeExtension(editing)) });
    if (editing) this.view.focus();
    this.options.onChange?.();
  }

  /** Whether the user has changes that are not saved. */
  get dirty(): boolean {
    const { doc } = this.view.state;
    return !doc.eq(this.loaded) && !doc.eq(this.untouched);
  }

  /** Whether the text differs from the loaded text, even if the user did not touch it. */
  get differs(): boolean {
    return !this.view.state.doc.eq(this.loaded);
  }

  /** Call after saving `text`. The user may have typed more since. */
  markSaved(text: string) {
    this.loaded = this.untouched = Text.of(text.split("\n"));
    this.options.onChange?.();
  }

  /** Replaces the text, keeping the scroll position. */
  load(text: string) {
    const old = this.text;
    let from = 0;
    while (from < old.length && old[from] === text[from]) from++;
    let end = 0;
    while (end < Math.min(old.length, text.length) - from && old.at(-1 - end) === text.at(-1 - end)) end++;
    this.view.dispatch({
      changes: { from, to: old.length - end, insert: text.slice(from, text.length - end) },
      annotations: Transaction.addToHistory.of(false),
    });
    this.markSaved(text);
  }

  revealAll(shown: boolean) {
    this.view.dispatch({ effects: revealAll.of(shown) });
  }

  goToLine(number: number) {
    const { doc } = this.view.state;
    const line = doc.line(Math.min(Math.max(number, 1), doc.lines));
    this.view.dispatch({
      selection: { anchor: line.from },
      effects: EditorView.scrollIntoView(line.from, { y: "center" }),
    });
  }

  /** Starts editing the value of `key`, adding an empty entry if there is none. */
  focusKey(key: string) {
    this.editing = true;
    const find = () => parseEnv(this.text).findLast((e) => e.key === key && !e.commented);
    let entry = find();
    if (!entry) {
      const { doc } = this.view.state;
      const lastLineEmpty = doc.line(doc.lines).length === 0;
      this.view.dispatch({
        changes: { from: doc.length, insert: lastLineEmpty ? `${key}=\n` : `\n${key}=` },
        annotations: Transaction.addToHistory.of(false),
      });
      this.untouched = this.view.state.doc;
      entry = find();
    }
    if (!entry) return;
    const { from, to } = innerValue(this.text, entry);
    this.view.dispatch({
      selection: EditorSelection.range(from, to),
      effects: EditorView.scrollIntoView(from, { y: "center" }),
    });
    this.view.focus();
  }

  destroy() {
    this.view.destroy();
  }
}
