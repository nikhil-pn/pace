#!/usr/bin/env node
// Writes the upload file for the Stellar Disbursement Platform for one payday.
//
//   npm run sdp -- programmes/people.example.csv       the newest payday
//   npm run sdp -- my-people.csv 12 C...:0 > out.csv   payday 12 of programme 0
import { readFileSync } from "node:fs";

import { disbursementFile, toAmount } from "../lib/sdp.mjs";
import { connect, read } from "../lib/stellar.mjs";
import { WASM, recordFile } from "./files.mjs";

const [path, wanted, programme] = process.argv.slice(2);
if (!path) {
  console.error("usage: npm run sdp -- people.csv [payday] [contract:programme]");
  process.exit(2);
}
const recorded = () => {
  const { stipend } = JSON.parse(readFileSync(recordFile("ukraine"), "utf8"));
  return `${stipend.id}:${stipend.programme}`;
};
const [contract, id] = (programme ?? recorded()).split(":");
const stipend = connect(contract, WASM.stipend);
const state = await read(stipend, "state", { id: Number(id) });
const number = Number(wanted ?? state?.opened);
const payday = await read(stipend, "payday", { id: Number(id), payday: number - 1 });
if (!payday) {
  console.error(`programme ${id} has not opened payday ${number}`);
  process.exit(1);
}
try {
  const file = disbursementFile(readFileSync(path, "utf8"), {
    perShare: payday.amount,
    paymentId: `pace-${id}-${number}`,
  });
  process.stdout.write(file.csv);
  console.error(
    `payday ${number}: ${toAmount(payday.amount)} per share, ${file.people} rows, ` +
      `${file.shares} shares, ${toAmount(file.total)} in total`,
  );
  if (file.shares !== payday.shares) {
    console.error(`WARNING: the programme pays ${payday.shares} shares on this payday`);
  }
} catch (error) {
  console.error(`${path}: ${error.message}`);
  process.exitCode = 1;
}
