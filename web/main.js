import { computeRound } from "../lib/compute.mjs";
import { DATASETS, parseRounds } from "../lib/datasets.mjs";
import { drawChart } from "./chart.js";

const EXPLORER = "https://stellar.expert/explorer/testnet";
const GOODS = {
  BREAD: "Bread, kg",
  FLOUR: "Wheat flour, kg",
  RICE: "Rice, kg",
  BUCKWHEAT: "Buckwheat, kg",
  OIL: "Sunflower oil, litre",
  SUGAR: "Sugar, kg",
  ONIONS: "Onions, kg",
  PORK: "Pork, kg",
};
const WHY = {
  followed: "follows the basket",
  floor: "held at the floor, because the basket got cheaper",
  "step limit": "held back by the monthly limit",
  ceiling: "held at the ceiling",
  "feed refused": "repeats the last amount, because the feed refused this month",
};

const byId = (id) => document.getElementById(id);
const money = (value) =>
  value.toLocaleString("en", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const cents = (value) => money(Number(value) / 100);
const tokens = (value) => Number(value) / 1e7;
const monthName = (date, month = "long") =>
  new Date(`${date}T00:00:00Z`).toLocaleDateString("en", {
    month,
    year: "numeric",
    timeZone: "UTC",
  });

function element(tag, text, attributes = {}) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  return node;
}
const link = (text, kind, id) =>
  element("a", text, {
    href: `${EXPLORER}/${kind}/${id}`,
    target: "_blank",
    rel: "noopener",
  });

/** Fills a table. Each row is a list of texts or nodes; the first is its header. */
function fillTable(table, headings, rows, refused = () => false) {
  const head = element("thead");
  head.append(element("tr"));
  headings.forEach((h) => head.firstChild.append(element("th", h, { scope: "col" })));
  const body = element("tbody");
  rows.forEach((cells, i) => {
    const row = element("tr");
    if (refused(i)) row.className = "refused";
    cells.forEach((cell, column) => {
      const box = column ? element("td") : element("th", undefined, { scope: "row" });
      box.append(cell);
      row.append(box);
    });
    body.append(row);
  });
  table.replaceChildren(head, body);
}

async function load(name) {
  const dataset = DATASETS[name];
  const get = async (path) => {
    const reply = await fetch(path);
    if (!reply.ok) throw new Error(`${path}: ${reply.status}`);
    return reply;
  };
  const [csv, record] = await Promise.all([
    get(dataset.file).then((r) => r.text()),
    get(`deployments/${name}.json`).then((r) => r.json()),
  ]);
  return { dataset, record, rounds: parseRounds(dataset, csv) };
}

function showUkraine({ dataset, record, rounds }) {
  const amounts = record.rounds.map((r) => tokens(r.amount));
  const fixed = dataset.stipend.base;
  const paid = amounts.reduce((sum, amount) => sum + amount, 0);
  const extra = Math.round(paid - fixed * amounts.length).toLocaleString("en");
  const first = Number(record.rounds[0].basket);
  const rise = Math.round((Number(record.rounds.at(-1).basket) / first - 1) * 100);
  byId("chart-summary").textContent =
    `The basket rose ${rise}%. Over ${amounts.length} months Pace paid each person ` +
    `${extra} more than a fixed ${fixed.toLocaleString("en")} would have.`;

  let current = record.rounds.findIndex((r) => r.reason === "feed refused");
  const mark = drawChart(byId("chart"), {
    label:
      `Line chart. The payout rises from ${fixed} to ${Math.round(amounts.at(-1))}, ` +
      `against a fixed payment of ${fixed}. The table below has every value.`,
    ticks: [3_000, 3_500, 4_000, 4_500, 5_000, 5_500],
    reference: { value: fixed, label: `fixed payment ${fixed.toLocaleString("en")}` },
    points: record.rounds.map((r, i) => ({
      value: amounts[i],
      refused: r.basket === "0",
      tick: r.date.slice(5, 7) === "01" ? r.date.slice(0, 4) : undefined,
      tip: [
        money(amounts[i]),
        monthName(r.date),
        r.basket === "0" ? "feed refused this month" : `basket ${cents(r.basket)} UAH`,
      ],
    })),
    onSelect: show,
  });

  function show(index) {
    current = index;
    mark(index);
    const entry = record.rounds[index];
    const result = computeRound(dataset, rounds[index]);
    const names = Object.keys(dataset.basket);
    byId("previous").disabled = index === 0;
    byId("next").disabled = index === rounds.length - 1;
    byId("month-name").textContent = monthName(entry.date);
    const failed = names.filter((_, i) => result.items[i].verdict !== "accepted");
    byId("month-verdict").textContent =
      (failed.length
        ? `No basket price: ${failed.join(", ").toLowerCase()} differed by more than ` +
          `${dataset.maxSpreadBps / 100}% between cities. `
        : `The basket cost ${cents(entry.basket)} UAH. `) +
      `Each person received ${money(amounts[index])}: ${WHY[entry.reason]}.`;
    fillTable(
      byId("month-prices"),
      ["UAH", ...dataset.sources, "Median", "Spread", "In basket"],
      names.map((name, i) => [
        GOODS[name],
        ...rounds[index].reports.map((r) => cents(r.prices[i])),
        failed.includes(name) ? "refused" : cents(result.items[i].median),
        `${(result.items[i].spreadBps / 100).toFixed(1)}%`,
        `× ${dataset.basket[name]}`,
      ]),
      (i) => failed.includes(names[i]),
    );
    byId("month-links").replaceChildren(
      element("span", "Transactions:"),
      ...entry.reports.map((id, i) => link(`${dataset.sources[i]} report`, "tx", id)),
      link("Feed verdict", "tx", entry.settle),
      link("Payday", "tx", entry.open),
      ...entry.claims.map((id, i) => link(`Payment ${i + 1}`, "tx", id)),
    );
  }
  byId("previous").addEventListener("click", () => show(current - 1));
  byId("next").addEventListener("click", () => show(current + 1));
  show(current);

  fillTable(
    byId("all-months"),
    ["Month", "Basket, UAH", "Payout", "Why", "Verdict", "Payday"],
    record.rounds.map((r, i) => [
      monthName(r.date, "short"),
      r.basket === "0" ? "refused" : cents(r.basket),
      money(amounts[i]),
      r.reason,
      link("open", "tx", r.settle),
      link("open", "tx", r.open),
    ]),
    (i) => record.rounds[i].basket === "0",
  );
  byId("contracts").replaceChildren(
    "On Stellar testnet: ",
    link("feed contract", "contract", record.feed.id),
    ", ",
    link("stipend contract", "contract", record.stipend.id),
    ".",
  );
}

function showKochi({ dataset, record, rounds }) {
  let last = 0;
  drawChart(byId("kochi"), {
    label: "Line chart. Chicken stays between 384 and 406 rupees a kilogram for 17 weeks.",
    ticks: [300, 350, 400, 450],
    points: record.rounds.map((r, i) => {
      const refused = r.basket === "0";
      if (!refused) last = Number(r.basket) / 100;
      const month = r.date.slice(0, 7);
      const starts = i > 0 && record.rounds[i - 1].date.slice(0, 7) !== month;
      return {
        value: last,
        refused,
        tick: starts ? monthName(r.date, "short").split(" ")[0] : undefined,
        tip: [
          refused ? "refused" : `₹${last}`,
          `Friday ${r.date}`,
          rounds[i].reports.map((p) => `₹${Number(p.prices[0]) / 100}`).join(" · "),
        ],
      };
    }),
  });
  const id = record.feed.id;
  byId("contracts").append(" Kochi: ", link("feed contract", "contract", id), ".");
}

function enableCheck(replays) {
  const button = byId("run-check");
  const status = byId("check-result");
  button.addEventListener("click", async () => {
    button.disabled = true;
    status.textContent = "Loading the checker…";
    try {
      const { checkReplay } = await import("../lib/check.mjs");
      const bytes = async (name) =>
        new Uint8Array(await (await fetch(`wasm/${name}.wasm`)).arrayBuffer());
      const wasm = { feed: await bytes("pace_feed"), stipend: await bytes("pace_stipend") };
      let passed = 0;
      const problems = [];
      for (const replay of replays) {
        const result = await checkReplay({ ...replay, wasm }, (check) => {
          status.textContent = `${passed + check.passed} values match so far…`;
        });
        passed += result.passed;
        problems.push(...result.problems);
      }
      status.textContent = problems.length
        ? `${problems.length} values differ. First: ${problems[0]}`
        : `All ${passed} on-chain values match the public data.`;
    } catch (error) {
      status.textContent = `Could not reach the network: ${error.message}. Try again.`;
    }
    button.disabled = false;
  });
}

const ukraine = await load("ukraine");
showUkraine(ukraine);
const kochi = await load("kochi");
showKochi(kochi);
enableCheck([ukraine, kochi]);
