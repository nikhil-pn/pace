import assert from "node:assert/strict";
import test from "node:test";

import { computePaydays, computeRound, judge, median } from "./compute.mjs";
import { loadRounds } from "../cli/files.mjs";
import { DATASETS, toCents, toDate, toTimestamp } from "./datasets.mjs";

const rules = { oldest: 100n, quorum: 3, maxSpreadBps: 2_000 };
const say = (...prices) => prices.map((price) => ({ price, observedAt: 100n }));

test("median of odd and even lists", () => {
  assert.equal(median([5n, 1n, 3n]), 3n);
  assert.equal(median([4_000n, 4_101n]), 4_050n);
});

test("an item is refused for a missing, stale or distant price", () => {
  assert.equal(judge(say(10n, 10n, 0n), rules).verdict, "missing");
  const old = [...say(10n, 10n), { price: 10n, observedAt: 99n }];
  assert.equal(judge(old, rules).verdict, "stale");
  assert.deepEqual(judge(say(4_000n, 4_000n, 4_801n), rules), {
    verdict: "spread",
    median: 0n,
    spreadBps: 2_003,
  });
  assert.equal(judge(say(4_000n, 4_000n, 4_800n), rules).verdict, "accepted");
});

test("prices are read exactly, never through floating point", () => {
  assert.equal(toCents("46.74"), 4_674n);
  assert.equal(toCents("19"), 1_900n);
  assert.equal(toCents("376.5"), 37_650n);
  assert.equal(toCents(""), 0n);
  assert.throws(() => toCents("1.234"));
});

test("dates survive the round trip", () => {
  assert.equal(toDate(toTimestamp("2024-01-15")), "2024-01-15");
});

test("payouts respect the step, floor and ceiling, and repeat on a refusal", () => {
  const terms = { base: 100n, floor: 100n, ceiling: 130n, maxStepBps: 1_000 };
  const got = computePaydays(terms, [10n, 0n, 12n, 12n, 90n, 90n, 5n]);
  assert.deepEqual(
    got.map((p) => [p.amount, p.reason]),
    [
      [100n, "followed"],
      [100n, "feed refused"],
      [110n, "step limit"],
      [120n, "followed"],
      [130n, "ceiling"],
      [130n, "ceiling"],
      [117n, "step limit"],
    ],
  );
});

test("small movements wait until they add up to the trigger", () => {
  const terms = {
    base: 1_000n,
    floor: 900n,
    ceiling: 1_500n,
    maxStepBps: 1_000,
    triggerBps: 500,
    startPrice: 100n,
  };
  const got = computePaydays(terms, [100n, 104n, 105n, 0n, 109n, 100n, 99n]);
  assert.deepEqual(
    got.map((p) => [p.amount, p.reason]),
    [
      [1_000n, "followed"],
      [1_000n, "below trigger"],
      [1_050n, "followed"],
      [1_050n, "feed refused"],
      [1_050n, "below trigger"],
      [1_050n, "below trigger"],
      [990n, "followed"],
    ],
  );
});

test("Ukraine: 34 months, two refused because of buckwheat", () => {
  const rounds = loadRounds(DATASETS.ukraine);
  assert.equal(rounds.length, 34);
  const refused = rounds.filter((r) => computeRound(DATASETS.ukraine, r).basket === 0n);
  assert.deepEqual(
    refused.map((r) => r.date),
    ["2024-09-15", "2024-10-15"],
  );
});

test("Kochi: 17 Fridays, the last refused because one app went silent", () => {
  const rounds = loadRounds(DATASETS.kochi);
  assert.equal(rounds.length, 17);
  const results = rounds.map((r) => computeRound(DATASETS.kochi, r).items[0].verdict);
  assert.equal(results.at(-1), "stale");
  assert.equal(results.filter((v) => v !== "accepted").length, 1);
});
