#!/usr/bin/env node
// Runs the command from the package for this system, which also holds the app.
const { spawn, spawnSync } = require("node:child_process");
const { realpathSync } = require("node:fs");
const { constants } = require("node:os");
const { systems } = require("./systems.json");

const system = systems.find(({ os, cpu }) => os === process.platform && cpu.includes(process.arch));
const fail = (message) => {
  console.error(`plainview: ${message}`);
  process.exit(1);
};
if (!system) fail(`there is no version for ${process.platform} on ${process.arch} yet`);

let command;
try {
  command = require.resolve(`${system.name}/${system.command}`);
} catch {
  fail(`the package ${system.name} is missing. Install plainview again, with optional dependencies`);
}

// What the command says when npm should install a newer version.
const LEAVE_IT_TO_NPM = 86;
const isGlobal = () => {
  const root = spawnSync("npm root -g", { shell: true, encoding: "utf8" }).stdout?.trim();
  return !!root && __dirname.startsWith(realpathSync(root));
};
const updating = process.argv[2] === "update";
if (updating && !isGlobal()) fail("this copy is not installed globally. Use npx plainview@latest, or update it in your project");

const child = spawn(command, process.argv.slice(2), { stdio: "inherit", env: { ...process.env, PLAINVIEW_NPM: "1" } });
// Whoever stops this means the command, which may be waiting for an answer.
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => child.kill(signal));
child.on("error", (error) => fail(`cannot run its command: ${error.message}`));
child.on("exit", (code, signal) => {
  if (updating && code === LEAVE_IT_TO_NPM) {
    const npm = spawnSync("npm install -g plainview@latest", { shell: true, stdio: "inherit" });
    process.exit(npm.status ?? 1);
  }
  process.exit(code ?? 128 + constants.signals[signal]);
});
