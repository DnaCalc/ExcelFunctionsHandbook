#!/usr/bin/env node
// Runs the fixed input battery EFH-B1 on the engine readers use and writes data/battery/. See README.md.
//   node tools/efh-battery/battery.mjs [--engine DIR] [--check]
import { readdir, readFile, writeFile, mkdir } from "node:fs/promises";
import { availableParallelism } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { Worker } from "node:worker_threads";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const LABEL = "The answers of DNA Calc's own engine. No Excel was involved.";
const TIMEOUT_MS = 20000;

// The rows, in their fixed order. `literal` is written into the formula at every argument position;
// `cell` is put in B1, and the formula refers to B1 there: a blank cell cannot be written into a
// formula, and Excel's formula bar takes neither extreme number.
const VALUES = [
  ["zero", { literal: "0" }],
  ["negative-one", { literal: "-1" }],
  ["empty-string", { literal: '""' }],
  ["boolean-true", { literal: "TRUE" }],
  ["empty-range", { cell: null, shown: "blank" }],
  ["error-na", { literal: "#N/A" }],
  ["max-double", { cell: Number.MAX_VALUE, shown: "1.7976931348623157E+308" }],
  ["min-subnormal", { cell: Number.MIN_VALUE, shown: "4.9406564584124654E-324" }],
  ["inline-array", { literal: "{1,2;3,4}" }],
  ["text-numeral", { literal: '"2.5"' }],
];

const INFIX = {
  OP_ADD: "+", OP_SUBTRACT: "-", OP_MULTIPLY: "*", OP_DIVIDE: "/", OP_POWER: "^", OP_CONCAT: "&",
  OP_EQUAL: "=", OP_NOT_EQUAL: "<>", OP_LESS_THAN: "<", OP_LESS_EQUAL: "<=",
  OP_GREATER_THAN: ">", OP_GREATER_EQUAL: ">=",
};
const PREFIX = { OP_NEGATE: "-", OP_UNARY_PLUS: "+" };
const POSTFIX = { OP_PERCENT: "%" };

const notRun = reason => ({ input: "", skip: reason });

function cases(entry) {
  const name = entry.surface_name;
  const operator = entry.entry_kind === "built_in_operator";
  const determinism = entry.classification?.determinism_class;
  const { min, max } = entry.arity;
  const call = (argument, count) => {
    if (name in INFIX) return `=${argument}${INFIX[name]}${argument}`;
    if (name in PREFIX) return `=${PREFIX[name]}${argument}`;
    if (name in POSTFIX) return `=${argument}${POSTFIX[name]}`;
    return `=${name}(${Array(count).fill(argument).join(",")})`;
  };
  let skip = null;
  if (operator && !(name in INFIX || name in PREFIX || name in POSTFIX))
    skip = "the operator works on references, and the battery supplies only values";
  else if (determinism && determinism !== "Deterministic")
    skip = "the answer depends on the time, on chance or on something outside the workbook";
  const rows = VALUES.map(([label, value]) => {
    if (skip) return [label, notRun(skip)];
    const count = Math.min(Math.max(min, 1), max);
    if (value.literal !== undefined) return [label, { input: call(value.literal, count) }];
    const formula = call("B1", count);
    return [label, { input: `${formula} with B1 ${value.shown}`, formula, inputs: { B1: value.cell } }];
  });
  const counted = (label, count, none) =>
    rows.push([label, skip ? notRun(skip) : none ? notRun(none) : { input: call("1", count) }]);
  counted("too-few-args", min - 1,
    operator ? "an operator has a fixed form" : min === 0 ? "the function can be called with no arguments" : null);
  counted("too-many-args", max + 1, operator ? "an operator has a fixed form" : null);
  return rows;
}

// 17 significant digits read back to the same number. An overflow code has no decimal form.
function number(value) {
  const n = new DataView(new BigUint64Array([BigInt(value.bits)]).buffer).getFloat64(0, true);
  return Number.isNaN(n) ? "nan" : Number.isFinite(n) ? n.toExponential(16) : n > 0 ? "inf" : "-inf";
}

function cell(value) {
  return value.kind === "number" ? number(value) : value.kind === "text" ? JSON.stringify(value.display) : value.display;
}

function outcome(result) {
  const value = result.value;
  if (result.status === "refused") return ["refused", result.diagnostics.join(" ") || "no reason given", null];
  if (!value) return ["no-answer", result.message || result.status, null];
  if (value.cells) {
    const shown = `{${value.cells.map(row => row.map(cell).join(",")).join(";")}}`;
    return ["array", value.truncated ? `${shown} (the start of ${value.rows} rows by ${value.columns} columns)` : shown, null];
  }
  if (value.kind === "number") return ["number", number(value), value.bits];
  return [value.kind === "logical" ? "boolean" : value.kind, value.display, null];
}

// Runs the requests in order in one worker; a request that hangs or breaks the engine ends that
// worker, and the next request starts a new one.
async function run(engine, requests) {
  const results = [];
  while (results.length < requests.length) {
    await new Promise(done => {
      const worker = new Worker(new URL("worker.mjs", import.meta.url), {
        workerData: { engine, requests: requests.slice(results.length) },
      });
      let timer;
      const stop = result => { clearTimeout(timer); if (result) results.push(result); worker.removeAllListeners(); worker.terminate().then(done); };
      const wait = () => { clearTimeout(timer); timer = setTimeout(() => stop({ status: "no-answer", message: "no answer within 20 seconds" }), TIMEOUT_MS); };
      wait();
      worker.on("message", result => {
        if (result.status === "engine-error") return stop(result);
        results.push(result);
        if (results.length === requests.length) stop(); else wait();
      });
      worker.on("error", () => stop({ status: "no-answer", message: "the engine stopped" }));
    });
  }
  return results;
}

async function battery(engine, entry) {
  const rows = cases(entry);
  const asked = rows.filter(([, row]) => !row.skip);
  const results = await run(engine, asked.map(([, row]) => ({ formula: row.formula ?? row.input, inputs: row.inputs })));
  const revision = results.find(result => result.engine_revision)?.engine_revision;
  return {
    revision,
    file: commit => ({
      schema: "efh.battery/v2",
      function_id: entry.function_id,
      surface_name: entry.surface_name,
      battery_id: "EFH-B1",
      engine_commit: commit,
      rows: rows.map(([label, row]) => {
        const [kind, display, bits] = row.skip ? ["not-run", row.skip, null] : outcome(results.shift());
        return { label, input_display: row.input, outcome_kind: kind, outcome_display: display, outcome_bits: bits };
      }),
      label: LABEL,
    }),
  };
}

const args = process.argv.slice(2);
const check = args.includes("--check");
const engine = resolve(args.includes("--engine") ? args[args.indexOf("--engine") + 1] : join(ROOT, "site/engine"));
const functions = join(ROOT, "data/functions");
const out = join(ROOT, "data/battery");
const names = (await readdir(functions)).filter(name => name.endsWith(".json")).sort();
const made = {};
let next = 0;
await Promise.all(Array.from({ length: Math.min(4, availableParallelism()) }, async () => {
  while (next < names.length) {
    const name = names[next++];
    made[name] = await battery(engine, JSON.parse(await readFile(join(functions, name), "utf8")));
  }
}));
const commit = JSON.parse(await readFile(join(engine, "source.json"), "utf8")).revision;
const wrong = Object.values(made).filter(entry => entry.revision && entry.revision !== commit);
if (wrong.length) throw new Error(`the engine in ${engine} reports ${wrong[0].revision}, not ${commit}`);

const counts = {};
const stale = [];
await mkdir(out, { recursive: true });
for (const name of names) {
  const file = made[name].file(commit);
  for (const row of file.rows) counts[row.outcome_kind] = (counts[row.outcome_kind] || 0) + 1;
  const text = JSON.stringify(file, null, 2) + "\n";
  if (!check) await writeFile(join(out, name), text);
  else if (text !== await readFile(join(out, name), "utf8").catch(() => "")) stale.push(name);
}
const extra = (await readdir(out)).filter(name => !names.includes(name));
console.log(JSON.stringify({ entries: names.length, engine_commit: commit, rows: counts, stale, extra }, null, 2));
if (stale.length || extra.length) process.exitCode = 1;
