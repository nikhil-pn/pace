// Turns one Pace payday into an upload file for the Stellar Disbursement Platform
// (SDP), the open-source tool that aid agencies use to pay people by phone number.
//
// The agency's payout account is then the only recipient on chain, with one share
// per person. Pace decides the amount and locks the money, the SDP delivers it, and
// nobody's phone number or address is written to the chain by Pace.
//
// The limits below are the SDP's own, from its public source code:
// https://github.com/stellar/stellar-disbursement-platform-backend

const MAX_ROWS = 10_000;
const MAX_ID = 64;
const CONTACTS = ["phone", "email"];
const COLUMNS = [...CONTACTS, "id", "verification", "walletAddress", "shares"];
const PHONE = /^\+[1-9]\d{6,14}$/;
const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
const UNIT = 10_000_000n;

/** 50766543210n -> "5076.654321": exact, without trailing zeros. */
export function toAmount(units) {
  const fraction = String(units % UNIT).padStart(7, "0");
  return `${units / UNIT}.${fraction}`.replace(/\.?0+$/, "");
}

function parse(csv) {
  const [header, ...lines] = csv
    .replace(/^\uFEFF/, "")
    .trim()
    .split(/\r?\n/);
  if (csv.includes('"')) throw new Error("the list must not contain quotation marks");
  const columns = header.split(",").map((name) => name.trim());
  const unknown = columns.filter((name) => !COLUMNS.includes(name));
  if (unknown.length) throw new Error(`unknown column: ${unknown.join(", ")}`);
  if (CONTACTS.filter((name) => columns.includes(name)).length !== 1) {
    throw new Error("the list needs either a phone or an email column");
  }
  if (!columns.includes("id")) throw new Error("the list needs an id column");
  if (!lines.length) throw new Error("the list is empty");
  if (lines.length > MAX_ROWS) throw new Error(`more than ${MAX_ROWS} people`);
  const people = lines.map((line, i) => {
    const cells = line.split(",").map((cell) => cell.trim());
    if (cells.length !== columns.length) {
      throw new Error(`line ${i + 2} has ${cells.length} cells, not ${columns.length}`);
    }
    return Object.fromEntries(columns.map((name, column) => [name, cells[column]]));
  });
  return { columns, people };
}

function problemWith(person, contact, seen) {
  const value = person[contact].toLowerCase();
  if (!(contact === "phone" ? PHONE : EMAIL).test(value)) return `not a valid ${contact}`;
  if (seen.has(value)) return `the same ${contact} is on line ${seen.get(value)}`;
  if (!person.id || person.id.length > MAX_ID) return "the id is empty or too long";
  if (!/^[1-9]\d{0,3}$/.test(person.shares ?? "1")) return "shares must be 1 to 9999";
  return undefined;
}

/**
 * `csv` lists people with the columns `phone` or `email`, `id`, and if wanted
 * `verification`, `walletAddress` and `shares`. Each one gets `perShare` times
 * their shares. Returns the file with its totals, or throws and names the line.
 */
export function disbursementFile(csv, { perShare, paymentId }) {
  if (perShare <= 0n) throw new Error("this payday pays nothing");
  const { columns, people } = parse(csv);
  const contact = columns.find((name) => CONTACTS.includes(name));
  const kept = columns.filter((name) => name !== "shares");
  const seen = new Map();
  let shares = 0n;
  const rows = people.map((person, i) => {
    const problem = problemWith(person, contact, seen);
    if (problem) throw new Error(`line ${i + 2}: ${problem}`);
    seen.set(person[contact].toLowerCase(), i + 2);
    const own = BigInt(person.shares ?? 1);
    shares += own;
    const amount = toAmount(perShare * own);
    return [...kept.map((name) => person[name]), amount, paymentId].join(",");
  });
  const header = [...kept, "amount", "paymentID"].join(",");
  return {
    csv: `${[header, ...rows].join("\n")}\n`,
    people: people.length,
    shares: Number(shares),
    total: perShare * shares,
  };
}
