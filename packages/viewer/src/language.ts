import { HighlightStyle, LanguageDescription, syntaxHighlighting, type LanguageSupport } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { tagHighlighter, tags as t } from "@lezer/highlight";

/** Endings the language list does not know, and the one to treat them as. */
const ALIASES: Record<string, string> = {
  jsonc: "json", json5: "json", webmanifest: "json", mts: "ts", cts: "ts", zsh: "sh", fish: "sh",
  lock: "toml", svg: "xml", plist: "xml", svelte: "html", astro: "html",
};

/** Loads only the one language that is needed. */
export async function loadLanguage(path: string): Promise<LanguageSupport | null> {
  const name = path.split("/").at(-1)!;
  const ending = name.split(".").at(-1)!.toLowerCase();
  const found =
    LanguageDescription.matchFilename(languages, name) ??
    LanguageDescription.matchFilename(languages, `x.${ALIASES[ending] ?? ending}`);
  return found ? found.load() : null;
}

// Classes, so that the colours follow the theme in CSS.
export const highlighting = syntaxHighlighting(
  tagHighlighter([
    { tag: [t.keyword, t.modifier, t.operatorKeyword, t.controlKeyword, t.definitionKeyword], class: "pv-keyword" },
    { tag: [t.string, t.special(t.string), t.regexp, t.attributeValue], class: "pv-string" },
    { tag: [t.number, t.bool, t.null, t.atom, t.unit, t.color], class: "pv-number" },
    { tag: [t.comment, t.meta, t.processingInstruction], class: "pv-comment" },
    { tag: [t.typeName, t.className, t.namespace, t.tagName], class: "pv-type" },
    { tag: [t.function(t.variableName), t.function(t.propertyName), t.macroName], class: "pv-function" },
    { tag: [t.propertyName, t.attributeName, t.labelName], class: "pv-property" },
    { tag: t.heading, class: "pv-heading" },
    { tag: t.strong, class: "pv-strong" },
    { tag: t.emphasis, class: "pv-emphasis" },
    { tag: [t.link, t.url], class: "pv-link" },
    { tag: t.invalid, class: "pv-invalid" },
  ]) as HighlightStyle,
);
