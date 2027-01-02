// Makes the files that are published to npm, with the version from Cargo.toml:
//   node pack.mjs <folder for the result>                         the main package
//   node pack.mjs <folder for the result> <system> <file or app>…  the one for a system
import { execSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";

const here = import.meta.dirname;
const read = (file) => readFileSync(join(here, file), "utf8");
const { systems } = JSON.parse(read("systems.json"));
const main = JSON.parse(read("package.json"));
const version = read("../../Cargo.toml").match(/^version = "(.+)"$/m)[1];

const [result, os, ...contents] = process.argv.slice(2);
const folder = mkdtempSync(join(tmpdir(), "plainview-npm-"));
const write = (file, text) => writeFileSync(join(folder, file), text);
if (os) {
  const { name, command, ...needs } = systems.find((system) => system.os === os);
  const { license, homepage, repository } = main;
  const about = { name, version, description: `plainview for ${os}. Install the package plainview instead.`, license, homepage, repository };
  write("package.json", JSON.stringify({ ...about, os: [needs.os], cpu: needs.cpu, libc: needs.libc, preferUnplugged: true }, null, 2));
  write("README.md", `# ${name}\n\nThe part of [plainview](https://www.npmjs.com/package/plainview) for one system. Install that package instead.\n`);
  for (const path of contents) cpSync(path, join(folder, basename(path)), { recursive: true });
  readFileSync(join(folder, command));
} else {
  const optionalDependencies = Object.fromEntries(systems.map(({ name }) => [name, version]));
  write("package.json", JSON.stringify({ version, ...main, optionalDependencies }, null, 2));
  for (const file of ["README.md", ...main.files]) cpSync(join(here, file), join(folder, file));
}
cpSync(join(here, "../../LICENSE"), join(folder, "LICENSE"));
mkdirSync(result, { recursive: true });
execSync(`npm pack --pack-destination "${resolve(result)}"`, { cwd: folder, stdio: "inherit" });
rmSync(folder, { recursive: true });
