#!/usr/bin/env node
// Starts a programme on testnet that follows a live exchange rate, and records it
// in deployments/live.json.
//
//   npm run live -- programmes/euro-wage.json
import { readFileSync } from "node:fs";

import { Keypair } from "@stellar/stellar-sdk";

import { TOKEN_UNIT } from "../lib/datasets.mjs";
import { REFLECTOR, sepAsset } from "../lib/live.mjs";
import {
  connect,
  createAccounts,
  explorer,
  fundedAccount,
  issueToken,
  send,
} from "../lib/stellar.mjs";
import { WASM, recordFile } from "./files.mjs";
import { saveKeys, saveRecord } from "./run.mjs";

const HOUR = 3_600;
const path = process.argv[2];
if (!path) {
  console.error("usage: npm run live -- programmes/euro-wage.json");
  process.exit(2);
}
const plan = JSON.parse(readFileSync(path, "utf8"));
const stipend = JSON.parse(readFileSync(recordFile("ukraine"), "utf8")).stipend.id;

const treasury = await fundedAccount();
const funder = Keypair.random();
const people = Array.from({ length: plan.people }, () => Keypair.random());
saveKeys("live", {
  treasury,
  funder,
  ...Object.fromEntries(people.map((k, i) => [`person-${i + 1}`, k])),
});
await createAccounts(treasury, [funder, ...people], "100");

const deposit = plan.ceiling * plan.people * plan.paydays;
const token = await issueToken(
  treasury,
  plan.token,
  [funder, ...people],
  deposit.toString(),
);
const every = plan.everyHours * HOUR;
const first = Math.floor(Date.now() / 1000 / every) * every;
const units = (whole) => BigInt(whole) * TOKEN_UNIT;
const created = await send(connect(stipend, WASM.stipend, funder), "create", {
  terms: {
    funder: funder.publicKey(),
    token,
    feed: REFLECTOR,
    asset: sepAsset(plan.follows),
    paydays: Array.from({ length: plan.paydays }, (_, i) => BigInt(first + i * every)),
    base: units(plan.base),
    floor: units(plan.floor),
    ceiling: units(plan.ceiling),
    start_price: 0n,
    trigger_bps: plan.triggerPercent * 100,
    max_step_bps: plan.maxStepPercent * 100,
    notice: plan.noticePaydays,
    grace: BigInt(plan.graceHours * HOUR),
    max_price_age: BigInt(plan.maxPriceAgeMinutes * 60),
  },
  people: people.map((k) => ({ address: k.publicKey(), shares: 1 })),
  deposit: units(deposit),
});
saveRecord(recordFile("live"), {
  network: "testnet",
  started: new Date().toISOString(),
  stipend,
  id: created.result,
  create: created.hash,
  token: { id: token, code: plan.token },
  plan,
});
console.log(`programme ${created.result} created: ${explorer("tx", created.hash)}`);
console.log("run `npm run keeper` to open the paydays that are due");
