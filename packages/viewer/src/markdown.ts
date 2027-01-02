import DOMPurify from "dompurify";
import { marked } from "marked";

/** Renders Markdown without scripts, styles or forms. The app's own rules block remote images. */
export function renderMarkdown(text: string): HTMLElement {
  const dom = document.createElement("article");
  dom.className = "pv-markdown";
  dom.tabIndex = 0;
  dom.setAttribute("aria-label", "Preview");
  const body = text.replace(/^---\n[\s\S]*?\n---(\n|$)/, "");
  const safe: DocumentFragment | null = DOMPurify.sanitize(marked.parse(body, { async: false }), {
    RETURN_DOM_FRAGMENT: true,
    FORBID_TAGS: ["style", "form", "button", "textarea", "select", "dialog", "iframe"],
    FORBID_ATTR: ["style", "class", "id", "name"],
  });
  if (safe) dom.append(safe);
  return dom;
}
