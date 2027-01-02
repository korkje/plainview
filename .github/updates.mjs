// Signs what the app can update itself with, and writes latest.json, where it looks:
//   TAURI_SIGNING_PRIVATE_KEY=… node .github/updates.mjs <version> <address of the files> <latest.json> <system>=<file>…
// The signature includes the version, so nobody can pass off an old one as new.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { basename } from "node:path";

const [version, address, output, ...files] = process.argv.slice(2);
const tauri = createRequire(new URL("../apps/desktop/package.json", import.meta.url)).resolve("@tauri-apps/cli/tauri.js");
const platforms = {};
for (const entry of files) {
  const [system, file] = entry.split("=");
  execFileSync(process.execPath, [tauri, "signer", "sign", "--app-version", version, file], {
    stdio: ["ignore", "ignore", "inherit"],
    env: { TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "", ...process.env },
  });
  platforms[system] = { url: `${address}/${basename(file)}`, signature: readFileSync(`${file}.sig`, "utf8").trim() };
}
writeFileSync(output, `${JSON.stringify({ version, platforms }, null, 2)}\n`);
