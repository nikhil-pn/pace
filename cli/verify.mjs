#!/usr/bin/env node
// Checks recorded replays against the public price files, and the live programme
// against its own rule. Needs no keys.
//
//   npm run verify                          both replays and the live programme
//   npm run verify -- path/to/record.json   one record, for example your own demo
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

import { checkReplay } from "../lib/check.mjs";
import { computeRound } from "../lib/compute.mjs";
import { DATASETS } from "../lib/datasets.mjs";
import { checkAmounts, readProgramme } from "../lib/live.mjs";
import { explorer } from "../lib/stellar.mjs";
import { WASM, loadRounds, recordFile } from "./files.mjs";

export async function verify(record) {
  const dataset = DATASETS[record.dataset];
  const rounds = loadRounds(dataset).slice(0, record.rounds.length);
  console.log(`${dataset.title}: ${rounds.length} rounds`);
  console.log(`  feed     ${explorer("contract", record.feed.id)}`);
  if (record.stipend) {
    console.log(`  stipend  ${explorer("contract", record.stipend.id)}`);
  }
  const { passed, problems } = await checkReplay({ record, dataset, rounds, wasm: WASM });
  const refused = rounds.filter((r) => computeRound(dataset, r).basket === 0n);
  console.log(`  refused  ${refused.map((r) => r.date).join(", ") || "none"}`);
  problems.forEach((problem) => console.log(`  MISMATCH ${problem}`));
  const total = passed + problems.length;
  console.log(`  ${passed} of ${total} on-chain values match the public data\n`);
  return problems.length === 0;
}

/** The live programme has no price file: its prices came from a public oracle. */
async function verifyLive({ stipend, id, plan }) {
  const programme = await readProgramme({ stipend, id }, WASM.stipend);
  const good = checkAmounts(programme);
  console.log(`${plan.title}, live from Reflector`);
  console.log(`  stipend  ${explorer("contract", stipend)}, programme ${id}`);
  console.log(
    `  ${programme.paydays.length} of ${plan.paydays} paydays opened, ` +
      `${good ? "every amount follows" : "MISMATCH: an amount does not follow"} the rule\n`,
  );
  return good;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const wanted = process.argv.slice(2).map((path) => pathToFileURL(path));
  const files = wanted.length ? wanted : ["ukraine", "kochi"].map(recordFile);
  const load = (file) => JSON.parse(readFileSync(file, "utf8"));
  let good = true;
  for (const file of files) good = (await verify(load(file))) && good;
  if (!wanted.length) good = (await verifyLive(load(recordFile("live")))) && good;
  process.exitCode = good ? 0 : 1;
}
