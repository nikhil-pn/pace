#!/usr/bin/env node
// Replays a whole price history on fresh contracts and records every
// transaction in deployments/<dataset>.json.
//
//   npm run replay -- ukraine
//   npm run replay -- kochi
import { DATASETS, loadRounds } from "./datasets.mjs";
import { describe, replay, saveRecord, setUp } from "./run.mjs";

const name = process.argv[2];
const dataset = DATASETS[name];
if (!dataset) {
  console.error(`usage: npm run replay -- <${Object.keys(DATASETS).join("|")}>`);
  process.exit(2);
}
const file = new URL(`../deployments/${name}.json`, import.meta.url);
const rounds = loadRounds(dataset);
const setup = await setUp(dataset, rounds, console.log);
await replay(dataset, rounds, setup, (entry, record) => {
  saveRecord(file, record);
  console.log(describe(dataset, entry));
});
saveRecord(file, setup.record);
console.log(`\nrecorded in deployments/${name}.json`);
