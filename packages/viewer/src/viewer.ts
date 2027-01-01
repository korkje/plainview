import { defaultKeymap, history, historyKeymap, redo, undo } from "@codemirror/commands";
import { findNext, findPrevious, highlightSelectionMatches, openSearchPanel, search, searchKeymap } from "@codemirror/search";
import { Compartment, EditorSelection, EditorState, Text, Transaction, type Extension } from "@codemirror/state";
import { Decoration, EditorView, drawSelection, highlightActiveLine, keymap, lineNumbers } from "@codemirror/view";
import { innerValue, parseEnv } from "./env";
import { highlighting, loadLanguage } from "./language";
import { envMask, hides, revealAll } from "./mask";
import { watchLongLines, wrapLines } from "./wrap";

export interface ViewerOptions {
  parent: HTMLElement;
  text: string;
  /** Mask values and allow jumping to a key. */
  env?: boolean;
  /** Used to choose the language. */
  path?: string;
  /** Mark the lines that do not appear in this other version. */
  compareWith?: string;
  /** Called when editing starts or stops, and when the text, `dirty` or `hasLongLines` may have changed. */
  onChange?: () => void;
  /** IDs of elements that say what to do with the file, for screen readers. */
  describedBy?: string;
}

const commands = { undo, redo, findNext, findPrevious, find: openSearchPanel };

/** The search panel writes these in lower case. */
const phrases = {
  next: "Next", previous: "Previous", all: "All", "match case": "Match Case", regexp: "Regex", "by word": "Whole Word",
  replace: "Replace", "replace all": "Replace All",
};

/** Above this many characters, highlighting costs more than it helps. */
const MAX_HIGHLIGHTED = 3_000_000;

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
  private readonly wrapping = new Compartment();
  private readonly language = new Compartment();
  private readonly changes = new Compartment();
  private changesShown = 0;
  private highlighted = Promise.resolve();
  /** Keeps typing out while the text is about to be replaced. */
  frozen = false;
  /** Whether lines too wide for the window have been seen. */
  hasLongLines = false;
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
          this.wrapping.of([]),
          watchLongLines((long) => {
            this.hasLongLines = long;
            options.onChange?.();
          }),
          this.language.of([]),
          this.changes.of([]),
          highlighting,
          // Lets the keyboard scroll, search and copy while read-only.
          EditorView.contentAttributes.of({ tabindex: "0", "aria-label": "File contents", ...(options.describedBy && { "aria-describedby": options.describedBy }) }),
          lineNumbers(),
          history(),
          drawSelection(),
          highlightSelectionMatches(),
          search({ top: true }),
          EditorState.changeFilter.of(() => !this.frozen),
          EditorState.phrases.of(phrases),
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
    if (options.path && !options.env && options.text.length < MAX_HIGHLIGHTED) this.highlighted = this.highlight(options.path);
  }

  private async highlight(path: string) {
    // Without its language, a file is still readable.
    const language = await loadLanguage(path).catch(() => null);
    if (language) this.view.dispatch({ effects: this.language.reconfigure(language) });
  }

  set wrap(wrap: boolean) {
    this.view.dispatch({ effects: this.wrapping.reconfigure(wrap ? wrapLines : []) });
  }

  /** Shows what changed since `original`, or stops if it is null. */
  async showChanges(original: string | null) {
    const mine = ++this.changesShown;
    // Removed lines are only highlighted if the language is known by now.
    if (original !== null) await this.highlighted;
    const extension =
      original === null
        ? []
        : (await import("@codemirror/merge")).unifiedMergeView({
            original,
            mergeControls: false,
            collapseUnchanged: { margin: 4, minSize: 8 },
            diffConfig: { scanLimit: 2000, timeout: 200 },
          });
    if (mine === this.changesShown) this.view.dispatch({ effects: this.changes.reconfigure(extension) });
  }

  run(command: keyof typeof commands) {
    // Searching starts with the selected text, which would show what is hidden.
    const { head, from, to } = this.view.state.selection.main;
    if (hides(this.view.state, from, to)) this.view.dispatch({ selection: { anchor: head } });
    commands[command](this.view);
  }

  /** The selected lines, such as `12` or `12-20`. */
  get selectedLines(): string {
    const { doc, selection } = this.view.state;
    const { from, to, empty } = selection.main;
    const first = doc.lineAt(from).number;
    const end = doc.lineAt(to);
    const last = !empty && to === end.from ? end.number - 1 : end.number;
    return last > first ? `${first}-${last}` : String(first);
  }

  get selectedText(): string {
    const { from, to } = this.view.state.selection.main;
    return this.view.state.sliceDoc(from, to);
  }

  /** The line at the top of the view. */
  get topLine(): number {
    const block = this.view.lineBlockAtHeight(this.view.scrollDOM.scrollTop);
    return this.view.state.doc.lineAt(block.from).number;
  }

  private modeExtension(editing: boolean): Extension {
    return [EditorState.readOnly.of(!editing), EditorView.editable.of(editing), editing ? highlightActiveLine() : []];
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
      filter: false,
    });
    this.markSaved(text);
  }

  revealAll(shown: boolean) {
    this.view.dispatch({ effects: revealAll.of(shown) });
  }

  goToLine(number: number, y: "center" | "start" = "center") {
    const { doc } = this.view.state;
    const line = doc.line(Math.min(Math.max(number, 1), doc.lines));
    this.view.dispatch({
      selection: { anchor: line.from },
      effects: EditorView.scrollIntoView(line.from, { y }),
    });
  }

  /** Starts editing the value of `key`, adding an empty entry if there is none. */
  focusKey(key: string) {
    this.editing = true;
    const find = () => parseEnv(this.text).findLast((e) => e.key === key && !e.commented);
    let entry = find();
    if (!entry) {
      const { doc } = this.view.state;
      const { dirty } = this;
      const lastLineEmpty = doc.line(doc.lines).length === 0;
      this.view.dispatch({
        changes: { from: doc.length, insert: lastLineEmpty ? `${key}=\n` : `\n${key}=` },
        annotations: Transaction.addToHistory.of(false),
      });
      if (!dirty) this.untouched = this.view.state.doc;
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
