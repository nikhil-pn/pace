// Programmes that follow a live public oracle: Reflector's exchange rates on
// testnet. Runs in Node and in browsers.
import { REASONS, computePaydays } from "./compute.mjs";
import { connect, fundedAccount, read, send } from "./stellar.mjs";

/** https://developers.stellar.org/docs/data/oracles/oracle-providers */
export const REFLECTOR = "CCSSOHTBL3LEWUCBBEB5NJFC2OKFRC74OWEIJIZLRJBGAAU4VMU5NV4W";
const RATE_DECIMALS = 14;

export const sepAsset = (symbol) => ({ tag: "Other", values: [symbol] });
export const toRate = (price) => Number(price) / 10 ** RATE_DECIMALS;

/** Reflector answers the same SEP-40 calls as our feed, so our interface fits. */
export const latestRate = (symbol, feedWasm) =>
  read(connect(REFLECTOR, feedWasm), "lastprice", { asset: sepAsset(symbol) });

/**
 * The oldest hour, up to six before `latest`, that the oracle still has a price for.
 * Oracles have gaps: gold, for example, can miss several hours.
 */
export async function hoursBack(symbol, latest, feedWasm) {
  const reflector = connect(REFLECTOR, feedWasm);
  const asset = sepAsset(symbol);
  const hours = [6, 5, 4, 3, 2, 1];
  const prices = await Promise.all(
    hours.map((hour) =>
      read(reflector, "price", { asset, timestamp: latest - BigInt(hour) * 3_600n }),
    ),
  );
  return hours.find((_, i) => prices[i]);
}

/** Everything a programme has on chain, one entry per opened payday. */
export async function readProgramme({ stipend, id }, stipendWasm) {
  const client = connect(stipend, stipendWasm);
  const [terms, state, places] = await Promise.all([
    read(client, "terms", { id }),
    read(client, "state", { id }),
    read(client, "places", { id }),
  ]);
  const indexes = Array.from({ length: state.opened }, (_, i) => i);
  const paydays = await Promise.all(
    indexes.map((payday) => read(client, "payday", { id, payday })),
  );
  return { terms, state, places, paydays };
}

/** Everyone with shares on a payday, as `{ address, shares }`. */
export const sharesOn = (places, payday) =>
  places.filter((place) => place.from <= payday && payday < place.until);

/** Recomputes the amounts of a programme from the prices it recorded. */
export function checkAmounts({ terms, paydays }) {
  const limits = {
    base: terms.base,
    floor: terms.floor,
    ceiling: terms.ceiling,
    maxStepBps: terms.max_step_bps,
    triggerBps: terms.trigger_bps,
    startPrice: terms.start_price,
  };
  const expected = computePaydays(
    limits,
    paydays.map((payday) => payday.price),
  );
  return paydays.every((payday, i) => payday.amount === expected[i].amount);
}

/**
 * Opens every payday that is due and pays everyone who was not paid yet. Anyone
 * may do this, so it uses a new throwaway account and needs no key.
 */
export async function keep({ stipend, id }, stipendWasm, log) {
  const reader = connect(stipend, stipendWasm);
  const { terms, state, places } = await readProgramme({ stipend, id }, stipendWasm);
  const now = BigInt(Math.floor(Date.now() / 1000));
  let client;
  const signed = async () =>
    (client ??= connect(stipend, stipendWasm, await fundedAccount()));

  let { opened } = state;
  while (opened < state.end && terms.paydays[opened] <= now) {
    const { hash, result } = await send(await signed(), "open", { id });
    log(`payday ${opened + 1} opened: ${REASONS[result.reason]}, ${result.amount}`, hash);
    opened += 1;
  }
  // Only the newest paydays can have someone unpaid: earlier runs paid the rest.
  for (let payday = Math.max(0, opened - 8); payday < opened; payday += 1) {
    for (const { address: recipient } of sharesOn(places, payday)) {
      if (await read(reader, "is_paid", { id, payday, recipient })) continue;
      const { hash } = await send(await signed(), "claim", { id, payday, recipient });
      log(`payday ${payday + 1} paid to ${recipient.slice(0, 6)}…`, hash);
    }
  }
  return opened;
}
