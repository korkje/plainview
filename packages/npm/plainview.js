#!/usr/bin/env node
// Runs the command from the package for this system, which also holds the app.
const { spawn } = require("node:child_process");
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

const child = spawn(command, process.argv.slice(2), { stdio: "inherit" });
// Whoever stops this means the command, which may be waiting for an answer.
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => child.kill(signal));
child.on("error", (error) => fail(`cannot run its command: ${error.message}`));
child.on("exit", (code, signal) => process.exit(code ?? 128 + constants.signals[signal]));
