import { parentPort, workerData } from "node:worker_threads";
import { readFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";
import { join } from "node:path";
const { default: init, evaluate } = await import(pathToFileURL(join(workerData.engine, "engine.js")));
await init({ module_or_path: await readFile(join(workerData.engine, "engine_bg.wasm")) });
for (const request of workerData.requests) {
  try {
    parentPort.postMessage(JSON.parse(evaluate(JSON.stringify(request))));
  } catch {
    parentPort.postMessage({ status: "engine-error", message: "the engine stopped" });
    break;
  }
}
