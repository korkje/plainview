import { RangeSetBuilder, countColumn, type Extension } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from "@codemirror/view";

/** How far in a line starts, in columns. */
const indentOf = (text: string, tabSize: number) => countColumn(/^[ \t]*(?=[^ \t])/.exec(text)?.[0] ?? "", tabSize);

function indents({ state, visibleRanges }: EditorView): DecorationSet {
  const marks = new RangeSetBuilder<Decoration>();
  for (const { from, to } of visibleRanges) {
    for (let at = from; at <= to; ) {
      const line = state.doc.lineAt(at);
      const columns = indentOf(line.text, state.tabSize);
      if (columns) {
        marks.add(line.from, line.from, Decoration.line({ class: "pv-indented", attributes: { style: `--indent: ${columns}ch` } }));
      }
      at = line.to + 1;
    }
  }
  return marks.finish();
}

/** Wraps long lines, and keeps what is wrapped as far in as the line itself. */
export const wrapLines: Extension = [
  EditorView.lineWrapping,
  ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = indents(view);
        this.docViewUpdate(view);
      }
      /** Removed lines are not part of the text, so they are out of reach for decorations. */
      docViewUpdate({ contentDOM, state }: EditorView) {
        for (const line of contentDOM.querySelectorAll<HTMLElement>(".cm-deletedLine:not(.pv-indented)")) {
          const columns = indentOf(line.textContent ?? "", state.tabSize);
          if (!columns) continue;
          line.classList.add("pv-indented");
          line.style.setProperty("--indent", `${columns}ch`);
        }
      }
      update({ view, docChanged, viewportChanged }: ViewUpdate) {
        if (docChanged || viewportChanged) this.decorations = indents(view);
      }
    },
    { decorations: (plugin) => plugin.decorations },
  ),
];

/**
 * Tells when lines that are too wide for the window have been seen, whether they wrap or not.
 * It stays that way until the window or the text size changes, so that it does not flicker while scrolling.
 */
export function watchLongLines(onChange: (long: boolean) => void): Extension {
  let long = false;
  let measured = "";
  const look = (view: EditorView) =>
    view.requestMeasure({
      key: onChange,
      read: () => {
        const { clientWidth, scrollWidth } = view.scrollDOM;
        // It is hidden.
        if (!clientWidth) return long;
        const size = `${clientWidth} ${view.defaultCharacterWidth}`;
        if (long && size === measured) return true;
        measured = size;
        if (!view.lineWrapping) return scrollWidth > clientWidth;
        const lines = view.contentDOM.querySelectorAll<HTMLElement>(".cm-line, .cm-deletedLine");
        return [...lines].some((line) => line.offsetHeight > view.defaultLineHeight * 1.5);
      },
      write: (now) => {
        if (now !== long) onChange((long = now));
      },
    });
  return [
    ViewPlugin.define((view) => (look(view), {})),
    EditorView.updateListener.of(({ view, geometryChanged, viewportChanged }) => {
      if (geometryChanged || viewportChanged) look(view);
    }),
  ];
}
