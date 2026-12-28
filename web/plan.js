// The budget planner: the contract's arithmetic on the real prices, with rules
// the visitor chooses.
import { computePaydays, computeRound } from "../lib/compute.mjs";
import { TOKEN_UNIT } from "../lib/datasets.mjs";
import { drawChart } from "./chart.js";
import { byId, element, money, monthName, tokens } from "./page.js";

const units = (whole) => BigInt(Math.round(whole * 100)) * (TOKEN_UNIT / 100n);
const whole = (value) => Math.round(value).toLocaleString("en");

/** Round numbers around a range, for the y axis. */
function axis(low, high) {
  const size = 10 ** Math.floor(Math.log10(Math.max(high - low, high * 0.05)));
  const step = [0.5, 1, 2, 5, 10].map((n) => n * size).find((s) => (high - low) / s <= 5);
  const ticks = [];
  for (let tick = Math.floor(low / step) * step; tick < high + step; tick += step) {
    ticks.push(tick);
  }
  return ticks;
}

export function showPlanner({ dataset, rounds }) {
  const form = byId("plan-form");

  function update() {
    const value = (name) => Number(form.elements[name].value);
    const [base, floor, ceiling] = ["base", "floor", "ceiling"].map(value);
    form.elements.floor.max = base;
    form.elements.ceiling.min = base;
    if (!form.checkValidity()) return;

    const rules = { ...dataset, maxSpreadBps: Math.round(value("spread") * 100) };
    const baskets = rounds.map((round) => computeRound(rules, round).basket);
    const paydays = computePaydays(
      {
        base: units(base),
        floor: units(floor),
        ceiling: units(ceiling),
        maxStepBps: Math.round(value("step") * 100),
        triggerBps: Math.round(value("trigger") * 100),
      },
      baskets,
    );
    const amounts = paydays.map((payday) => tokens(payday.amount));
    const people = value("people");
    const total = amounts.reduce((sum, amount) => sum + amount, 0) * people;
    const first = Number(baskets.find((basket) => basket > 0n) ?? 0);
    const lastBasket = Number(baskets.findLast((basket) => basket > 0n) ?? 0);
    const changes = amounts.filter((a, i) => a !== (i ? amounts[i - 1] : base)).length;
    const refused = baskets.filter((basket) => basket === 0n).length;
    const keeps = (amount) =>
      first ? `${Math.round((amount / base / (lastBasket / first)) * 100)}%` : "unknown";

    // Food each payment buys, against the first month, where the feed has a price.
    const covers = baskets
      .map((basket, i) => (amounts[i] / base) * (first / Number(basket || 1n)))
      .filter((_, i) => baskets[i] > 0n);
    const worst = Math.min(1, ...covers);

    const numbers = [
      ["Total for everyone", whole(total)],
      ["More than a fixed payment", whole(total - base * people * rounds.length)],
      ["Deposit that can never run short", whole(ceiling * people * rounds.length)],
      ["Food the last payment buys, against the first", keeps(amounts.at(-1))],
      ["The same with a fixed payment", keeps(base)],
      ["Food it buys in the worst month", `${Math.round(worst * 100)}%`],
      ["Times the amount changes", String(changes)],
      ["Months the feed refuses", String(refused)],
    ];
    byId("plan-numbers").replaceChildren(
      ...numbers.map(([name, number]) => {
        const box = element("div");
        box.append(element("dt", name), element("dd", number));
        return box;
      }),
    );
    drawChart(byId("plan-chart"), {
      label: `Line chart of the planned payment, from ${whole(base)} to ${whole(amounts.at(-1))}.`,
      ticks: axis(Math.min(base, ...amounts), Math.max(base, ...amounts)),
      reference: { value: base, label: `fixed payment ${whole(base)}` },
      points: amounts.map((amount, i) => ({
        value: amount,
        refused: baskets[i] === 0n,
        tick: rounds[i].date.slice(5, 7) === "01" ? rounds[i].date.slice(0, 4) : undefined,
        tip: [money(amount), monthName(rounds[i].date), paydays[i].reason],
      })),
    });
  }
  form.addEventListener("input", update);
  form.addEventListener("submit", (event) => event.preventDefault());
  update();
}
