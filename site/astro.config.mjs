import { unified } from "@astrojs/markdown-remark";
import react from "@astrojs/react";
import { defineConfig } from "astro/config";

/** Turns links such as `cli.md`, which work on GitHub, into links that work here. */
const docsLinks = () => (tree) => {
  const visit = (node) => {
    if (node.type === "link") node.url = node.url.replace(/^([\w-]+)\.md(?=#|$)/, "/docs/$1/");
    node.children?.forEach(visit);
  };
  visit(tree);
};

export default defineConfig({
  site: "https://plainview.ola.dev",
  integrations: [react()],
  redirects: { "/docs": "/docs/getting-started/" },
  markdown: {
    processor: unified({ remarkPlugins: [docsLinks] }),
    shikiConfig: { themes: { light: "github-light", dark: "github-dark" }, defaultColor: false },
  },
});
