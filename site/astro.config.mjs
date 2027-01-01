import { unified } from "@astrojs/markdown-remark";
import react from "@astrojs/react";
import { defineConfig } from "astro/config";

const KEYS = /^([⌃⌥⇧⌘]+.|((Ctrl|Alt|Shift)\+)+.+|Ctrl|Esc|[A-Z0+-])$/;

/** Turns links such as `cli.md`, which work on GitHub, into links that work here, and marks keys as keys. */
const docs = () => (tree) => {
  const visit = (node) => {
    if (node.type === "inlineCode" && KEYS.test(node.value)) node.data = { ...node.data, hName: "kbd" };
    if (node.type === "link") node.url = node.url.replace(/^([\w-]+)\.md(?=#|$)/, "/docs/$1/");
    node.children?.forEach(visit);
  };
  visit(tree);
};

export default defineConfig({
  site: "https://plainview.ola.dev",
  integrations: [react()],
  // Pages are ready by the time a link is clicked.
  prefetch: { prefetchAll: true },
  // Scripts in the page itself would be blocked by our own security policy.
  vite: { build: { assetsInlineLimit: 0 } },
  redirects: { "/docs": "/docs/getting-started/" },
  markdown: {
    processor: unified({ remarkPlugins: [docs] }),
    shikiConfig: { themes: { light: "github-light", dark: "github-dark" }, defaultColor: false },
  },
});
