// Deploys Pace on testnet and replays a price history through it.
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

import { Keypair } from "@stellar/stellar-sdk";

import { REASONS, VERDICTS } from "../lib/compute.mjs";
import { TOKEN_UNIT, feedConfig } from "../lib/datasets.mjs";
import {
  connect,
  createAccounts,
  deploy,
  fundedAccount,
  issueToken,
  send,
  uploadWasm,
} from "../lib/stellar.mjs";
import { WASM } from "./files.mjs";

const TOKEN_CODE = "tUAH"; // a worthless test currency, issued per run
const tokens = (whole) => BigInt(whole) * TOKEN_UNIT;

function writeFile(url, text, mode) {
  const path = fileURLToPath(url);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text, { mode });
}

export const saveRecord = (url, record) =>
  writeFile(url, `${JSON.stringify(record, null, 2)}\n`);

/** Test keys of a run, kept in the git-ignored `.keys` folder. */
export function saveKeys(label, keys) {
  const lines = Object.entries(keys).map(
    ([role, k]) => `${role} ${k.publicKey()} ${k.secret()}`,
  );
  const url = new URL(`../.keys/${label}-${Date.now()}.txt`, import.meta.url);
  writeFile(url, `${lines.join("\n")}\n`, 0o600);
}

/** Creates the accounts, the contracts and, if the dataset has one, a programme. */
export async function setUp(dataset, rounds, log) {
  const treasury = await fundedAccount();
  const reporters = dataset.sources.map(() => Keypair.random());
  const households = dataset.stipend?.households ?? [];
  const people = households.map(() => Keypair.random());
  const keeper = Keypair.random();
  const opener = Keypair.random();
  const funder = Keypair.random();
  const everyone = [
    ...reporters,
    keeper,
    ...(dataset.stipend ? [opener, funder, ...people] : []),
  ];
  saveKeys(dataset.name, {
    treasury,
    keeper,
    ...Object.fromEntries(reporters.map((k, i) => [`reporter-${i + 1}`, k])),
    ...(dataset.stipend && {
      opener,
      funder,
      ...Object.fromEntries(people.map((k, i) => [`person-${i + 1}`, k])),
    }),
  });
  await createAccounts(treasury, everyone, "500");
  log(`accounts ready (${everyone.length + 1}, funded by Friendbot)`);

  const feedHash = await uploadWasm(treasury, WASM.feed);
  const config = feedConfig(
    dataset,
    reporters.map((k) => k.publicKey()),
  );
  const feed = await deploy(treasury, feedHash, { config });
  log(`feed      ${feed.id}`);

  const record = {
    network: "testnet",
    dataset: dataset.name,
    started: new Date().toISOString(),
    feed: { id: feed.id, deploy: feed.hash, wasm: feedHash },
    reporters: Object.fromEntries(
      dataset.sources.map((source, i) => [source, reporters[i].publicKey()]),
    ),
    rounds: [],
  };
  const actors = { reporters, keeper, opener, funder, people };
  if (!dataset.stipend) return { actors, record };

  const { base, floor, ceiling, maxStepBps, triggerBps, notice } = dataset.stipend;
  const shares = households.reduce((sum, size) => sum + size, 0);
  // Enough for every payday at the ceiling: the programme can never run short.
  const deposit = BigInt(ceiling) * BigInt(shares * rounds.length);
  const token = await issueToken(
    treasury,
    TOKEN_CODE,
    [funder, ...people],
    deposit.toString(),
  );
  log(`token     ${token} (${TOKEN_CODE}, a test currency)`);
  const stipendHash = await uploadWasm(treasury, WASM.stipend);
  const stipend = await deploy(treasury, stipendHash, null);
  log(`stipend   ${stipend.id}`);

  const created = await send(connect(stipend.id, WASM.stipend, funder), "create", {
    terms: {
      funder: funder.publicKey(),
      token,
      feed: feed.id,
      asset: { tag: "Other", values: ["BASKET"] },
      paydays: rounds.map((r) => r.timestamp),
      base: tokens(base),
      floor: tokens(floor),
      ceiling: tokens(ceiling),
      start_price: 0n, // the first accepted basket
      trigger_bps: triggerBps,
      max_step_bps: maxStepBps,
      notice,
      grace: 7n * 86_400n,
      max_price_age: 0n, // our feed answers for the exact payday
    },
    people: people.map((k, i) => ({ address: k.publicKey(), shares: households[i] })),
    deposit: tokens(deposit),
  });
  log(`programme ${created.result} created, ${deposit} ${TOKEN_CODE} locked\n`);
  record.token = { id: token, code: TOKEN_CODE, issuer: treasury.publicKey() };
  record.stipend = {
    id: stipend.id,
    deploy: stipend.hash,
    wasm: stipendHash,
    programme: created.result,
    create: created.hash,
    recipients: people.map((k) => k.publicKey()),
  };
  return { actors, record };
}

/**
 * Sends every round through the contracts. Each account sends one transaction at
 * a time, and the accounts work side by side, like a production line.
 */
export async function replay(dataset, rounds, { actors, record }, onRound) {
  const feedAs = (k) => connect(record.feed.id, WASM.feed, k);
  const stipendAs = (k) => connect(record.stipend.id, WASM.stipend, k);

  /** One worker that handles rounds in order, waiting for `inputs` first. */
  const line = (inputs, work) => {
    let previous = Promise.resolve();
    return rounds.map((round, i) => {
      previous = previous
        .then(() => Promise.all(inputs.map((input) => input[i])))
        .then((ready) => work(round, i, ready));
      previous.catch(() => {}); // reported once, by the final await
      return previous;
    });
  };

  const reported = actors.reporters.map((keypair, who) => {
    const feed = feedAs(keypair);
    return line([], ({ timestamp, reports }) =>
      send(feed, "report", {
        reporter: keypair.publicKey(),
        timestamp,
        observed_at: reports[who].observedAt,
        prices: reports[who].prices,
      }),
    );
  });
  const keeperFeed = feedAs(actors.keeper);
  const settled = line(reported, ({ timestamp }) =>
    send(keeperFeed, "settle", { timestamp }),
  );
  let opened = [];
  let claimed = [];
  if (record.stipend) {
    const id = record.stipend.programme;
    const openerStipend = stipendAs(actors.opener);
    opened = line([settled], () => send(openerStipend, "open", { id }));
    claimed = actors.people.map((keypair) => {
      const stipend = stipendAs(keypair);
      return line([opened], (_, payday) =>
        send(stipend, "claim", { id, payday, recipient: keypair.publicKey() }),
      );
    });
  }

  for (const [i, round] of rounds.entries()) {
    const reports = await Promise.all(reported.map((r) => r[i]));
    const verdict = await settled[i];
    const entry = {
      date: round.date,
      basket: verdict.result.basket.toString(),
      items: verdict.result.items.map((item) => VERDICTS[item.verdict]),
      reports: reports.map((r) => r.hash),
      settle: verdict.hash,
    };
    if (record.stipend) {
      const payday = await opened[i];
      entry.amount = payday.result.amount.toString();
      entry.reason = REASONS[payday.result.reason];
      entry.open = payday.hash;
      entry.claims = (await Promise.all(claimed.map((r) => r[i]))).map((r) => r.hash);
    }
    record.rounds.push(entry);
    onRound(entry, record);
  }
  if (record.stipend) {
    const closed = await send(stipendAs(actors.funder), "close", {
      id: record.stipend.programme,
    });
    record.stipend.close = closed.hash;
    record.stipend.refund = closed.result.toString();
  }
  record.finished = new Date().toISOString();
  return record;
}

/** One line per round for the terminal. */
export function describe(dataset, entry) {
  const cents = (text) => (Number(text) / 100).toFixed(2);
  const names = Object.keys(dataset.basket);
  const failed = entry.items.findIndex((verdict) => verdict !== "accepted");
  const price =
    failed < 0
      ? `basket ${cents(entry.basket).padStart(8)} ${dataset.base}`
      : `REFUSED: ${names[failed]} (${entry.items[failed]})`;
  const pay = entry.amount
    ? `per person ${(Number(entry.amount) / 1e7).toFixed(2)} (${entry.reason})`
    : "";
  return `${entry.date}  ${price.padEnd(28)} ${pay}`.trimEnd();
}
