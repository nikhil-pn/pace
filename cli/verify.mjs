#!/usr/bin/env node
// Recomputes everything a replay put on chain from the public price files, and
// compares. Reads only: no keys, no account, no cost.
//
//   npm run verify                          both recorded replays
//   npm run verify -- path/to/record.json   one record, for example your own demo
import { existsSync, readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

import { REASONS, VERDICTS, computePaydays, computeRound } from "./compute.mjs";
import { DATASETS, TOKEN_UNIT, feedConfig, loadRounds } from "./datasets.mjs";
import {
  connect,
  deployedWasmHash,
  explorer,
  mapLimit,
  read,
  readWasm,
  sha256,
} from "./stellar.mjs";

const RECORDS = ["ukraine", "kochi"].map(
  (name) => new URL(`../deployments/${name}.json`, import.meta.url),
);
const PARALLEL = 6;

const plain = (value) =>
  JSON.stringify(value, (_, v) => (typeof v === "bigint" ? `${v}` : v));

/** Collects comparisons and remembers which ones failed. */
class Checklist {
  passed = 0;
  problems = [];
  same(what, onChain, expected) {
    if (plain(onChain) === plain(expected)) this.passed += 1;
    else this.problems.push(`${what}: chain ${plain(onChain)}, data ${plain(expected)}`);
  }
}

async function verifyFeed(record, dataset, rounds, check) {
  const feed = connect(record.feed.id, "pace_feed");
  check.same(
    "feed code",
    await deployedWasmHash(record.feed.id),
    sha256(readWasm("pace_feed")),
  );
  const reporters = dataset.sources.map((source) => record.reporters[source]);
  const { items, ...rules } = await read(feed, "config");
  const expected = feedConfig(dataset, reporters);
  for (const [name, value] of Object.entries(rules)) {
    check.same(`feed rule ${name}`, value, expected[name]);
  }
  check.same(
    "basket",
    items.map((i) => [i.symbol, i.qty_milli]),
    expected.items.map((i) => [i.symbol, i.qty_milli]),
  );

  await mapLimit(rounds, PARALLEL, async (round) => {
    for (const [i, reporter] of reporters.entries()) {
      const report = await read(feed, "report_of", {
        timestamp: round.timestamp,
        reporter,
      });
      check.same(
        `${round.date} ${dataset.sources[i]} report`,
        [report?.observed_at, report?.prices],
        [round.reports[i].observedAt, round.reports[i].prices],
      );
    }
    const onChain = await read(feed, "round", { timestamp: round.timestamp });
    const own = computeRound(dataset, round);
    check.same(
      `${round.date} medians`,
      onChain?.items.map((i) => [VERDICTS[i.verdict], i.median, i.spread_bps]),
      own.items.map((i) => [i.verdict, i.median, i.spreadBps]),
    );
    check.same(`${round.date} basket`, onChain?.basket, own.basket);
  });
}

async function verifyStipend(record, dataset, rounds, check) {
  const stipend = connect(record.stipend.id, "pace_stipend");
  const id = record.stipend.programme;
  check.same(
    "stipend code",
    await deployedWasmHash(record.stipend.id),
    sha256(readWasm("pace_stipend")),
  );
  const terms = await read(stipend, "terms", { id });
  const limits = {
    base: BigInt(dataset.stipend.base) * TOKEN_UNIT,
    floor: BigInt(dataset.stipend.floor) * TOKEN_UNIT,
    ceiling: BigInt(dataset.stipend.ceiling) * TOKEN_UNIT,
    maxStepBps: dataset.stipend.maxStepBps,
  };
  check.same("stipend reads this feed", terms.feed, record.feed.id);
  check.same(
    "limits",
    [terms.base, terms.floor, terms.ceiling, terms.max_step_bps],
    [limits.base, limits.floor, limits.ceiling, limits.maxStepBps],
  );
  const baskets = rounds.map((round) => computeRound(dataset, round).basket);
  const expected = computePaydays(limits, baskets);
  await mapLimit(rounds, PARALLEL, async (round, i) => {
    const payday = await read(stipend, "payday", { id, payday: i });
    check.same(
      `${round.date} payout`,
      [payday?.price, payday?.amount, REASONS[payday?.reason]],
      [baskets[i], expected[i].amount, expected[i].reason],
    );
    for (const recipient of terms.recipients) {
      const paid = await read(stipend, "is_paid", { id, payday: i, recipient });
      check.same(`${round.date} paid ${recipient}`, paid, true);
    }
  });
}

export async function verify(record) {
  const dataset = DATASETS[record.dataset];
  const rounds = loadRounds(dataset).slice(0, record.rounds.length);
  const check = new Checklist();
  console.log(`${dataset.title}: ${rounds.length} rounds`);
  console.log(`  feed     ${explorer("contract", record.feed.id)}`);
  await verifyFeed(record, dataset, rounds, check);
  if (record.stipend) {
    console.log(`  stipend  ${explorer("contract", record.stipend.id)}`);
    await verifyStipend(record, dataset, rounds, check);
  }
  const refused = rounds.filter((r) => computeRound(dataset, r).basket === 0n);
  console.log(`  refused  ${refused.map((r) => r.date).join(", ") || "none"}`);
  check.problems.forEach((problem) => console.log(`  MISMATCH ${problem}`));
  const total = check.passed + check.problems.length;
  console.log(`  ${check.passed} of ${total} on-chain values match the public data\n`);
  return check.problems.length === 0;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const wanted = process.argv.slice(2).map((path) => pathToFileURL(path));
  const files = (wanted.length ? wanted : RECORDS).filter((file) => {
    const found = existsSync(file);
    if (!found) console.log(`no record at ${file.pathname}`);
    return found;
  });
  let good = files.length > 0;
  for (const file of files) {
    good = (await verify(JSON.parse(readFileSync(file, "utf8")))) && good;
  }
  process.exitCode = good ? 0 : 1;
}
