// Decides what to mask in a `.env` file. Twin of `crates/core/src/env.rs`, which
// says what changed. Both are tested against `fixtures/env.json`.

export interface EnvEntry {
  /** Null for a line that is neither an assignment nor a comment. It may be part of a secret. */
  key: string | null;
  commented: boolean;
  from: number;
  /** The value as written, including quotes and any comment after it. */
  valueFrom: number;
  valueTo: number;
}

const ASSIGNMENT = /^(#*[ \t]*(?:export[ \t]+)?)([A-Za-z_][\w.-]*)(?:[ \t]*=|:(?=[ \t]))[ \t]*/;

function closes(text: string, quote: string): boolean {
  let escaped = false;
  for (const c of text) {
    if (c === quote && !escaped) return true;
    escaped = c === "\\" && !escaped;
  }
  return false;
}

const trimEnd = (text: string) => text.replace(/[ \t]+$/, "");

/** Expects `\n` line endings. */
export function parseEnv(text: string): EnvEntry[] {
  const lines = text.split("\n");
  const entries: EnvEntry[] = [];
  let afterStray = false;
  let start = 0;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!;
    const lineStart = start;
    start += line.length + 1;
    const content = trimEnd(line);
    const from = lineStart + content.length - content.replace(/^[ \t]+/, "").length;
    const trimmed = text.slice(from, lineStart + content.length);
    if (trimmed === "") {
      afterStray = false;
      continue;
    }
    const commented = trimmed.startsWith("#");
    const match = ASSIGNMENT.exec(trimmed);
    const value = match ? trimmed.slice(match[0].length) : "";
    let valueTo = from + trimmed.length;
    if (commented) {
      afterStray = false;
      if (match) entries.push({ key: match[2]!, commented, from, valueFrom: from + match[0].length, valueTo });
      continue;
    }
    if (!match || (value === "" ? afterStray : /^=+$/.test(value))) {
      afterStray = true;
      entries.push({ key: null, commented, from, valueFrom: from, valueTo });
      continue;
    }
    afterStray = false;
    const quote = value[0];
    if (quote && "\"'`".includes(quote) && !closes(value.slice(1), quote)) {
      let end = i + 1;
      while (end < lines.length && !closes(lines[end]!, quote)) end++;
      if (end === lines.length) end = i;
      while (i < end) {
        i++;
        valueTo = start + trimEnd(lines[i]!).length;
        start += lines[i]!.length + 1;
      }
    }
    entries.push({ key: match[2]!, commented, from, valueFrom: from + match[0].length, valueTo });
  }
  return entries;
}

/** The part of a value to replace: inside the quotes, and without any comment. */
export function innerValue(text: string, entry: EnvEntry): { from: number; to: number } {
  const value = text.slice(entry.valueFrom, entry.valueTo);
  const quoted = /^(["'`])((?:\\[\s\S]|(?!\1)[\s\S])*)\1/.exec(value);
  if (quoted) {
    return { from: entry.valueFrom + 1, to: entry.valueFrom + 1 + quoted[2]!.length };
  }
  const comment = /(^|[ \t]+)#/.exec(value);
  return { from: entry.valueFrom, to: entry.valueFrom + (comment ? comment.index : value.length) };
}
