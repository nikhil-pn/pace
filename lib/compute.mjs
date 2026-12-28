// The contracts' arithmetic, written a second time in JavaScript. `verify` uses
// it to recompute every on-chain number from the public data, so an error in
// either version shows up as a mismatch.

export const VERDICTS = ["accepted", "missing", "stale", "spread"];
export const REASONS = [
  "followed",
  "step limit",
  "floor",
  "ceiling",
  "feed refused",
  "feed silent",
  "below trigger",
  "pot shared",
];

const BPS = 10_000n;
const ascending = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const clamp = (x, low, high) => (x < low ? low : x > high ? high : x);

export function median(prices) {
  const sorted = [...prices].sort(ascending);
  const half = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[half] : (sorted[half - 1] + sorted[half]) / 2n;
}

/** Result of one item, given what each source said about it. */
export function judge(answers, { oldest, quorum, maxSpreadBps }) {
  const given = answers.filter((a) => a.price > 0n);
  const fresh = given.filter((a) => a.observedAt >= oldest).map((a) => a.price);
  if (fresh.length < quorum) {
    const verdict = given.length >= quorum ? "stale" : "missing";
    return { verdict, median: 0n, spreadBps: 0 };
  }
  const mid = median(fresh);
  const sorted = [...fresh].sort(ascending);
  const gap = sorted.at(-1) - sorted[0];
  const spreadBps = Number((gap * BPS + mid - 1n) / mid);
  return spreadBps > maxSpreadBps
    ? { verdict: "spread", median: 0n, spreadBps }
    : { verdict: "accepted", median: mid, spreadBps };
}

/** Whole round: one result per item plus the basket cost (0n if refused). */
export function computeRound(dataset, round) {
  const rules = {
    oldest: round.timestamp - BigInt(dataset.maxAge),
    quorum: dataset.sources.length,
    maxSpreadBps: dataset.maxSpreadBps,
  };
  const quantities = Object.values(dataset.basket);
  const items = quantities.map((_, i) =>
    judge(
      round.reports.map((r) => ({ observedAt: r.observedAt, price: r.prices[i] })),
      rules,
    ),
  );
  const complete = items.every((item) => item.verdict === "accepted");
  const milli = items.reduce(
    (sum, item, i) => sum + item.median * BigInt(Math.round(quantities[i] * 1000)),
    0n,
  );
  return { items, basket: complete ? milli / 1000n : 0n };
}

/** Amounts for a list of basket prices, where 0n is a refused round. */
export function computePaydays(terms, prices) {
  const { base, floor, ceiling, maxStepBps, triggerBps = 0, startPrice = 0n } = terms;
  let last = base;
  let start = startPrice;
  return prices.map((price) => {
    if (price === 0n) return { amount: last, reason: "feed refused" };
    start ||= price;
    const target = (base * price) / start;
    const gap = target > last ? target - last : last - target;
    if (gap > 0n && gap * BPS < last * BigInt(triggerBps)) {
      return { amount: last, reason: "below trigger" };
    }
    const step = (last * BigInt(maxStepBps)) / BPS;
    const stepped = clamp(target, last - step, last + step);
    const amount = clamp(stepped, floor, ceiling);
    const reason =
      amount < stepped
        ? "ceiling"
        : amount > stepped
          ? "floor"
          : stepped !== target
            ? "step limit"
            : "followed";
    last = amount;
    return { amount, reason };
  });
}
