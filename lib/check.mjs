// Recomputes everything a replay put on chain from the public price files, and
// compares. Reads only: no keys, no account, no cost. Runs in Node and browsers.
import { REASONS, VERDICTS, computePaydays, computeRound } from "./compute.mjs";
import { TOKEN_UNIT, feedConfig } from "./datasets.mjs";
import {
  connect,
  deployedWasmHash,
  mapLimit,
  read,
  sha256,
  tokenBalance,
} from "./stellar.mjs";

const PARALLEL = 6;

const plain = (value) =>
  JSON.stringify(value, (_, v) => (typeof v === "bigint" ? `${v}` : v));

/** Collects comparisons and remembers which ones failed. */
class Checklist {
  passed = 0;
  problems = [];

  constructor(onProgress) {
    this.onProgress = onProgress;
  }

  same(what, onChain, expected) {
    if (plain(onChain) === plain(expected)) this.passed += 1;
    else this.problems.push(`${what}: chain ${plain(onChain)}, data ${plain(expected)}`);
    this.onProgress(this);
  }
}

async function checkFeed({ record, dataset, rounds, wasm }, check) {
  const feed = connect(record.feed.id, wasm.feed);
  check.same("feed code", await deployedWasmHash(record.feed.id), sha256(wasm.feed));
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

async function checkStipend({ record, dataset, rounds, wasm }, check) {
  const stipend = connect(record.stipend.id, wasm.stipend);
  const id = record.stipend.programme;
  check.same(
    "stipend code",
    await deployedWasmHash(record.stipend.id),
    sha256(wasm.stipend),
  );
  const terms = await read(stipend, "terms", { id });
  const limits = {
    base: BigInt(dataset.stipend.base) * TOKEN_UNIT,
    floor: BigInt(dataset.stipend.floor) * TOKEN_UNIT,
    ceiling: BigInt(dataset.stipend.ceiling) * TOKEN_UNIT,
    maxStepBps: dataset.stipend.maxStepBps,
    triggerBps: dataset.stipend.triggerBps,
  };
  check.same("stipend reads this feed", terms.feed, record.feed.id);
  check.same(
    "limits",
    [terms.base, terms.floor, terms.ceiling, terms.max_step_bps, terms.trigger_bps],
    Object.values(limits),
  );
  const places = await read(stipend, "places", { id });
  check.same(
    "households",
    places.map((place) => place.shares),
    dataset.stipend.households,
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
    for (const { address } of places) {
      const paid = await read(stipend, "is_paid", { id, payday: i, recipient: address });
      check.same(`${round.date} paid ${address}`, paid, true);
    }
  });
  const perShare = expected.reduce((sum, payday) => sum + payday.amount, 0n);
  for (const { address, shares } of places) {
    check.same(
      `money that reached ${address}`,
      await tokenBalance(terms.token, address),
      perShare * BigInt(shares),
    );
  }
}

/**
 * Checks one replay. `replay` holds the deployment `record`, its `dataset`, the
 * `rounds` parsed from the public file and the `wasm` built from this source.
 */
export async function checkReplay(replay, onProgress = () => {}) {
  const check = new Checklist(onProgress);
  await checkFeed(replay, check);
  if (replay.record.stipend) await checkStipend(replay, check);
  return { passed: check.passed, problems: check.problems };
}
