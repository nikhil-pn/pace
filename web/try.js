// The live part of the page: a programme that runs on its own, and one that the
// visitor creates and pays from the browser. The Stellar SDK loads on demand.
import { CURRENCIES } from "../lib/currencies.mjs";
import { byId, element, fillTable, link, money, tokens } from "./page.js";

const HOUR = 3_600n;
const time = (seconds) =>
  new Date(Number(seconds) * 1000).toLocaleString("en", {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
    timeZone: "UTC",
    hour12: false,
  });
const wasm = async (name) =>
  new Uint8Array(await (await fetch(`wasm/${name}.wasm`)).arrayBuffer());

/** The programme that a scheduled job keeps going. */
export async function showLive() {
  const summary = byId("live-summary");
  try {
    const reply = await fetch("deployments/live.json");
    const { stipend, id, plan } = await reply.json();
    const { checkAmounts, readProgramme, toRate } = await import("../lib/live.mjs");
    const programme = await readProgramme({ stipend, id }, await wasm("pace_stipend"));
    const { terms, paydays } = programme;
    const next = terms.paydays[paydays.length];
    summary.textContent =
      `${plan.people} people are paid ${plan.base.toLocaleString("en")} test dollars, ` +
      `adjusted to the euro, every ${plan.everyHours} hours. ` +
      `Paydays so far: ${paydays.length}. ` +
      (checkAmounts(programme) ? "Every amount is what the rule says. " : "") +
      (next ? `Next: ${time(next)} UTC.` : "Finished.");
    fillTable(
      byId("live-table"),
      ["Payday, UTC", "1 euro in dollars", "Each person gets"],
      paydays
        .slice(-6)
        .reverse()
        .map((payday) => [
          time(payday.timestamp),
          payday.price ? toRate(payday.price).toFixed(4) : "no price",
          money(tokens(payday.amount)),
        ]),
    );
  } catch (error) {
    summary.textContent = `Could not read the contract: ${error.message}`;
  }
}

async function run({ stipend, symbol, name, amount, step }) {
  const live = await import("../lib/live.mjs");
  const chain = await import("../lib/stellar.mjs");
  const [feedWasm, stipendWasm] = [await wasm("pace_feed"), await wasm("pace_stipend")];
  const units = (value) => BigInt(Math.round(value * 1e7));

  const latest = await live.latestRate(symbol, feedWasm);
  const hours = latest && (await live.hoursBack(symbol, latest.timestamp, feedWasm));
  if (!hours) {
    throw new Error("Reflector has no recent prices for this one. Try another currency.");
  }
  step(`Reflector's newest price: ${time(latest.timestamp)} UTC`);
  const funder = await chain.fundedAccount();
  const person = chain.newKeypair();
  await chain.createAccounts(funder, [person], "10");
  step("Two test accounts created: a funder and a person");

  const client = chain.connect(stipend, stipendWasm, funder);
  // Two paydays that are both due: a few hours ago and the newest price.
  const paydays = [latest.timestamp - BigInt(hours) * HOUR, latest.timestamp];
  const created = await chain.send(client, "create", {
    terms: {
      funder: funder.publicKey(),
      token: chain.NATIVE_TOKEN,
      feed: live.REFLECTOR,
      asset: live.sepAsset(symbol),
      paydays,
      base: units(amount),
      floor: units(amount * 0.9),
      ceiling: units(amount * 1.1),
      start_price: 0n,
      trigger_bps: 0,
      max_step_bps: 500,
      notice: 0,
      grace: 24n * HOUR,
      max_price_age: HOUR / 2n,
    },
    people: [{ address: person.publicKey(), shares: 1 }],
    deposit: units(amount * 2.2),
  });
  const id = created.result;
  step("Programme created, money locked", created.hash);
  const results = [];
  for (const [payday] of paydays.entries()) {
    const opened = await chain.send(client, "open", { id });
    step(`Payday ${payday + 1} opened`, opened.hash);
    const paid = await chain.send(client, "claim", {
      id,
      payday,
      recipient: person.publicKey(),
    });
    step(`Payday ${payday + 1} paid: ${money(tokens(paid.result))}`, paid.hash);
    results.push(opened.result);
  }
  const [before, after] = results.map((payday) => live.toRate(payday.price).toPrecision(6));
  const unit = name === "gold" ? "An ounce of gold" : `1 ${symbol}`;
  return (
    `${unit} was worth ${before} dollars ${hours === 1 ? "an hour" : `${hours} hours`} ` +
    `ago and ${after} at the last price, ` +
    `so the payment went from ${money(tokens(results[0].amount))} to ` +
    `${money(tokens(results[1].amount))}.`
  );
}

/** The form that creates and pays a programme on testnet. */
export function enableRun(stipend) {
  const select = byId("run-currency");
  for (const [symbol, name] of Object.entries(CURRENCIES)) {
    select.append(element("option", name, { value: symbol }));
  }
  byId("run-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    const button = byId("run-button");
    const steps = byId("run-steps");
    const result = byId("run-result");
    button.disabled = true;
    result.textContent = "";
    steps.replaceChildren();
    const step = (text, hash) => {
      const line = element("li", text);
      if (hash) line.append(" ", link("see it", "tx", hash));
      steps.append(line);
    };
    try {
      result.textContent = await run({
        stipend,
        symbol: select.value,
        name: CURRENCIES[select.value],
        amount: Number(byId("run-amount").value),
        step,
      });
    } catch (error) {
      result.textContent = `This did not finish: ${error.message}`;
    }
    button.disabled = false;
  });
}
