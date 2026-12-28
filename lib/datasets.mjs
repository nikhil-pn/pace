// The two real price histories Pace replays, and the rules each one runs under.
const DAY = 86_400;
export const TOKEN_UNIT = 10_000_000n; // Stellar assets have 7 decimals

export const DATASETS = {
  ukraine: {
    name: "ukraine",
    title: "Ukraine, monthly, three cities",
    file: "data/ukraine.csv",
    sources: ["Kyiv", "Lviv", "Odesa"],
    // An example basket for one person and one month. Not an official one.
    basket: {
      BREAD: 7.5,
      FLOUR: 2,
      RICE: 1,
      BUCKWHEAT: 1.5,
      OIL: 1,
      SUGAR: 1.5,
      ONIONS: 2,
      PORK: 2,
    },
    base: "UAH",
    maxSpreadBps: 2_500,
    maxAge: 5 * DAY,
    stipend: {
      base: 3_600, // hryvnia per share, one share for each person
      floor: 3_600,
      ceiling: 5_400,
      triggerBps: 500,
      maxStepBps: 1_000,
      notice: 2,
      households: [1, 2, 4], // people in each household
    },
  },
  kochi: {
    name: "kochi",
    title: "Kochi, India, weekly, three grocery apps",
    file: "data/kochi.csv",
    sources: ["App A", "App B", "App C"],
    basket: { CHICKEN: 1 },
    base: "INR",
    maxSpreadBps: 2_500,
    maxAge: DAY,
    stipend: null, // feed only
  },
};

/** Unix time of a calendar date at 00:00 UTC. */
export const toTimestamp = (date) => BigInt(Date.parse(`${date}T00:00:00Z`) / 1000);

export const toDate = (timestamp) =>
  new Date(Number(timestamp) * 1000).toISOString().slice(0, 10);

/** "46.74" -> 4674n. An empty cell is 0n, which the feed reads as "no price". */
export function toCents(text) {
  if (text === "") return 0n;
  const [whole, fraction = ""] = text.split(".");
  if (!/^\d+$/.test(whole) || !/^\d{0,2}$/.test(fraction)) {
    throw new Error(`not a price: "${text}"`);
  }
  return BigInt(whole + fraction.padEnd(2, "0"));
}

/** Turns CSV text into rounds: one report per source, in `sources` order. */
export function parseRounds(dataset, csv) {
  const [header, ...lines] = csv.trim().split("\n");
  const columns = header.split(",");
  const rounds = new Map();
  for (const line of lines) {
    const cells = line.split(",");
    const row = Object.fromEntries(columns.map((name, i) => [name, cells[i]]));
    if (!rounds.has(row.date)) rounds.set(row.date, []);
    rounds.get(row.date)[dataset.sources.indexOf(row.source)] = {
      observedAt: toTimestamp(row.observed),
      prices: Object.keys(dataset.basket).map((item) => toCents(row[item])),
    };
  }
  return [...rounds].map(([date, reports]) => ({
    date,
    timestamp: toTimestamp(date),
    reports,
  }));
}

/** The feed's constructor argument for a dataset. */
export function feedConfig(dataset, reporters) {
  return {
    base: dataset.base,
    decimals: 2,
    resolution: BigInt(DAY),
    items: Object.entries(dataset.basket).map(([symbol, qty]) => ({
      symbol,
      qty_milli: Math.round(qty * 1000),
    })),
    reporters,
    quorum: dataset.sources.length,
    max_spread_bps: dataset.maxSpreadBps,
    max_age: BigInt(dataset.maxAge),
    window: 3_600n,
  };
}
