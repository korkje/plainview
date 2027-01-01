import { expect, test } from "vitest";
import fixtures from "../../../fixtures/env.json";
import { innerValue, parseEnv } from "../src/env";

test.each(fixtures)("$name", ({ text, entries }) => {
  const actual = parseEnv(text).map((e) => [e.key, text.slice(e.valueFrom, e.valueTo), e.commented]);
  expect(actual).toEqual(entries);
});

test.each([
  ["A=value", "value"],
  ["A=value # note", "value"],
  ["A=a#b", "a#b"],
  ['A="a # b" # note', "a # b"],
  ["A=", ""],
  ["A=# note", ""],
])("inner value of %s", (text, expected) => {
  const { from, to } = innerValue(text, parseEnv(text)[0]!);
  expect(text.slice(from, to)).toBe(expected);
});
