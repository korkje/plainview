// Checks that every link and image in the built site leads to a file in it.
import { existsSync, globSync, readFileSync } from "node:fs";

const broken = [];
for (const file of globSync("dist/**/*.html")) {
  const html = readFileSync(file, "utf8");
  const page = `/${file.slice(5).replace(/index\.html$/, "")}`;
  for (const [, link] of html.matchAll(/(?:href|src|srcset)="([^"]+)"/gi)) {
    const url = new URL(link, `http://site${page}`);
    if (url.host !== "site") continue;
    const path = `dist${decodeURIComponent(url.pathname)}`;
    if (!existsSync(path.endsWith("/") ? `${path}index.html` : path)) broken.push(`${page}: ${link}`);
    else if (url.hash && url.pathname === page && !html.includes(`id="${url.hash.slice(1)}"`)) broken.push(`${page}: ${link}`);
  }
}
if (broken.length) {
  console.error(`Broken links:\n${broken.join("\n")}`);
  process.exit(1);
}
console.log("All links work");
