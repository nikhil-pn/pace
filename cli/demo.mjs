#!/usr/bin/env node
// The one command: deploys fresh contracts on testnet, replays the first year of
// real prices, pays three people every month, then verifies the result.
import { DATASETS } from "../lib/datasets.mjs";
import { loadRounds, recordFile } from "./files.mjs";
import { describe, replay, saveRecord, setUp } from "./run.mjs";
import { explorer } from "../lib/stellar.mjs";
import { verify } from "./verify.mjs";

const MONTHS = 12;
const RECORD = recordFile("my-demo");

const dataset = DATASETS.ukraine;
const rounds = loadRounds(dataset).slice(0, MONTHS);
console.log("Pace demo on Stellar testnet. No wallet needed; takes a few minutes.\n");

const setup = await setUp(dataset, rounds, console.log);
await replay(dataset, rounds, setup, (entry, record) => {
  saveRecord(RECORD, record);
  console.log(describe(dataset, entry));
});
saveRecord(RECORD, setup.record);

const refund = Number(setup.record.stipend.refund) / 1e7;
console.log(`\nprogramme closed, ${refund.toFixed(2)} unspent went back to the funder`);
console.log(`last payout: ${explorer("tx", setup.record.rounds.at(-1).claims[0])}\n`);
console.log("Checking the chain against data/ukraine.csv ...");
process.exitCode = (await verify(setup.record)) ? 0 : 1;
