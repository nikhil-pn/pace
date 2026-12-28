#!/usr/bin/env node
// Attacks fresh copies of both contracts on testnet, in the roles of a stranger, a
// dishonest reporter and a dishonest funder, and records what happened in
// deployments/attacks.json. Exits with an error if any attack works.
import { Keypair } from "@stellar/stellar-sdk";

import { REASONS } from "../lib/compute.mjs";
import { sepAsset } from "../lib/live.mjs";
import {
  connect,
  createAccounts,
  deploy,
  explorer,
  finished,
  fundedAccount,
  issueToken,
  read,
  send,
  server,
  tokenBalance,
  uploadWasm,
  withRetry,
} from "../lib/stellar.mjs";
import { WASM, recordFile } from "./files.mjs";
import { saveKeys, saveRecord } from "./run.mjs";

const DAY = 86_400n;
const PRICE = 1_000n;
const today = (BigInt(Math.floor(Date.now() / 1000)) / DAY) * DAY;
const paydays = [5n, 4n, 3n, 2n, 1n].map((ago) => today - ago * DAY);
const tokens = (whole) => BigInt(whole) * 10_000_000n;
const record = { network: "testnet", started: new Date().toISOString(), attacks: [] };

/** Notes one attack. `held` says whether the contract behaved as promised. */
function note(who, attack, outcome, held, hash) {
  record.attacks.push({ who, attack, outcome, held, hash });
  console.log(`${held ? "held  " : "BROKEN"}  ${who}: ${attack}\n        ${outcome}`);
  if (hash) console.log(`        ${explorer("tx", hash)}`);
}

/** Tries a call that the contract must refuse with this error. */
async function refused(who, attack, error, client, method, args) {
  try {
    const { hash } = await send(client, method, args);
    note(who, attack, "it went through", false, hash);
  } catch ({ message }) {
    note(who, attack, message, message.includes(error));
  }
}

/** Puts an already simulated call on chain, whatever its signatures are worth. */
async function force(call, keypair) {
  call.built.sign(keypair);
  const { hash } = await server.sendTransaction(call.built);
  const { status } = await finished(hash);
  return { hash, failed: status === "FAILED" };
}

/** Sends a call that needs somebody else's signature, without that signature. */
async function forged(attack, client, method, args) {
  const { hash, failed } = await force(
    await withRetry(() => client[method](args)),
    stranger,
  );
  const outcome = failed ? "failed on chain: the signature is missing" : "it went through";
  note("Stranger", attack, outcome, failed, hash);
}

const treasury = await fundedAccount();
const [funder, single, family, stranger, friend, ...reporters] = Array.from(
  { length: 8 },
  () => Keypair.random(),
);
saveKeys("attack", { treasury, funder, single, family, stranger, friend, ...reporters });
await createAccounts(
  treasury,
  [funder, single, family, stranger, friend, ...reporters],
  "100",
);
const config = {
  base: "USD",
  decimals: 2,
  resolution: DAY,
  items: [{ symbol: "FOOD", qty_milli: 1000 }],
  reporters: reporters.map((k) => k.publicKey()),
  quorum: 3,
  max_spread_bps: 2_500,
  max_age: DAY,
  window: 3_600n,
};
const feed = await deploy(treasury, await uploadWasm(treasury, WASM.feed), { config });
const stipend = await deploy(treasury, await uploadWasm(treasury, WASM.stipend), null);
const holders = [funder, single, family, friend];
const token = await issueToken(treasury, "tUSD", holders, "10000");
record.feed = feed.id;
record.stipend = stipend.id;
console.log(`feed     ${explorer("contract", feed.id)}`);
console.log(`stipend  ${explorer("contract", stipend.id)}\n`);

const feedAs = (k) => connect(feed.id, WASM.feed, k);
const as = (k) => connect(stipend.id, WASM.stipend, k);
const holds = (k) => tokenBalance(token, k.publicKey());
const money = (units) => (Number(units) / 1e7).toFixed(2);

/** One round of prices, one per reporter. */
async function round(timestamp, prices) {
  const reports = reporters.map((k, i) =>
    send(feedAs(k), "report", {
      reporter: k.publicKey(),
      timestamp,
      observed_at: timestamp,
      prices: [prices[i]],
    }),
  );
  await Promise.all(reports);
  return send(feedAs(stranger), "settle", { timestamp });
}

const terms = {
  funder: funder.publicKey(),
  token,
  feed: feed.id,
  asset: sepAsset("BASKET"),
  paydays,
  base: tokens(100),
  floor: tokens(100),
  ceiling: tokens(150),
  start_price: 0n,
  trigger_bps: 0,
  max_step_bps: 1_000,
  notice: 2,
  grace: 7n * DAY,
  max_price_age: 0n,
};
const people = [
  { address: single.publicKey(), shares: 1 },
  { address: family.publicKey(), shares: 2 },
];
const deposit = tokens(150 * 3 * paydays.length);
const { result: id } = await send(as(funder), "create", { terms, people, deposit });
const open = async () => (await send(as(stranger), "open", { id })).result;
const claim = (k, payday, by = stranger) =>
  send(as(by), "claim", { id, payday, recipient: k.publicKey() });

// Payday 1: honest prices, attacks on the reports and on the payments.
const lie = {
  reporter: reporters[0].publicKey(),
  timestamp: paydays[0],
  observed_at: paydays[0],
  prices: [9n * PRICE],
};
await forged("posts a price in a reporter's name", feedAs(stranger), "report", lie);
const own = { ...lie, reporter: stranger.publicKey() };
await refused(
  "Stranger",
  "posts a price in their own name",
  "NotReporter",
  feedAs(stranger),
  "report",
  own,
);
await round(paydays[0], [PRICE, PRICE, PRICE]);
await refused(
  "Reporter",
  "changes an answer after the round",
  "RoundClosed",
  feedAs(reporters[0]),
  "report",
  lie,
);
await open();
const self = { id, payday: 0, recipient: stranger.publicKey() };
await refused(
  "Stranger",
  "claims money for themselves",
  "NotRecipient",
  as(stranger),
  "claim",
  self,
);
{
  const args = { id, payday: 0, recipient: single.publicKey() };
  const prepare = (k) => withRetry(() => as(k).claim(args));
  const calls = await Promise.all([stranger, friend].map(prepare));
  const sent = await Promise.all([force(calls[0], stranger), force(calls[1], friend)]);
  const balance = await holds(single);
  note(
    "Two strangers",
    "claim the same payment at the same moment",
    `${sent.filter((s) => s.failed).length} of 2 failed on chain, the person has ${money(balance)}`,
    balance === tokens(100) && sent.filter((s) => s.failed).length === 1,
    sent.find((s) => s.failed)?.hash,
  );
}
const helped = await claim(family, 0);
note(
  "Stranger",
  "claims somebody else's payment",
  `the payment went to its owner, who has ${money(await holds(family))}`,
  (await holds(family)) === tokens(200),
  helped.hash,
);

// Payday 2: one liar. Payday 3: all three lie together.
await round(paydays[1], [PRICE, PRICE, 3n * PRICE]);
const second = await open();
note(
  "One reporter of three",
  "posts three times the real price",
  `${REASONS[second.reason]}: everyone gets ${money(second.amount)} again`,
  second.amount === tokens(100) && second.price === 0n,
);
await round(paydays[2], [1_000n * PRICE, 1_000n * PRICE, 1_000n * PRICE]);
const third = await open();
note(
  "All reporters together",
  "post a thousand times the real price",
  `${REASONS[third.reason]}: the payment rises to ${money(third.amount)} and no further`,
  third.amount === tokens(110),
);

// Payday 4 is due, but nobody has opened it. The funder wants the money back.
await forged("ends somebody else's programme", as(stranger), "close", { id });
const cut = await send(as(funder), "set_shares", {
  id,
  recipient: family.publicKey(),
  shares: 0,
});
note(
  "Funder",
  "removes a family just before they are paid",
  `the removal starts at payday ${cut.result + 1}; paydays 4 and 5 stay theirs`,
  cut.result === 5,
  cut.hash,
);
const grab = { id, recipient: friend.publicKey(), shares: 10_000 };
await refused(
  "Funder",
  "adds their own account with 10,000 shares to empty the pot",
  "PotTooLow",
  as(funder),
  "set_shares",
  grab,
);
const free = deposit - 3n * (second.amount * 2n + third.amount);
const closed = await send(as(funder), "close", { id });
note(
  "Funder",
  "ends the programme just before a payday",
  `gets ${money(closed.result)} of ${money(free)}; two more paydays stay covered`,
  closed.result === free - 2n * 3n * terms.ceiling,
  closed.hash,
);
const again = await send(as(funder), "close", { id });
note(
  "Funder",
  "ends it a second time to get the rest",
  `gets ${money(again.result)}`,
  again.result === 0n,
  again.hash,
);
await refused(
  "Funder",
  "adds their own account while the programme ends",
  "Closing",
  as(funder),
  "set_shares",
  { ...grab, shares: 1 },
);

// The two promised paydays still pay, and every token is accounted for.
for (const payday of [3, 4]) {
  await round(paydays[payday], [PRICE, PRICE, PRICE]);
  await open();
}
await refused(
  "Stranger",
  "opens a payday after the end",
  "Finished",
  as(stranger),
  "open",
  { id },
);
for (const payday of [1, 2, 3, 4]) {
  await Promise.all([claim(single, payday, stranger), claim(family, payday, friend)]);
}
await send(as(funder), "close", { id });
const [one, two, back, left] = await Promise.all([
  holds(single),
  holds(family),
  holds(funder),
  tokenBalance(token, stipend.id),
]);
note(
  "Accounting",
  "after everything above",
  `person ${money(one)}, family ${money(two)}, funder ${money(back)}, contract ${money(left)}`,
  two === 2n * one && left === 0n && one + two + back === tokens(10_000),
);

const later = { ...terms, paydays: [today + DAY], notice: 0 };
const early = await send(as(funder), "create", { terms: later, people, deposit: 0n });
await refused(
  "Stranger",
  "opens a payday one day early",
  "TooEarly",
  as(stranger),
  "open",
  { id: early.result },
);

record.finished = new Date().toISOString();
saveRecord(recordFile("attacks"), record);
const broken = record.attacks.filter((attack) => !attack.held).length;
// One entry is the accounting check, not an attack.
console.log(
  `\n${record.attacks.length - 1} attacks and the accounting check: ${broken} problems`,
);
process.exitCode = broken ? 1 : 0;
