#!/usr/bin/env node
// Opens due paydays of the live programme and pays everyone. Needs no key: these
// calls are open to all, and money can only go to the people in the programme.
import { readFileSync } from "node:fs";

import { keep } from "../lib/live.mjs";
import { explorer } from "../lib/stellar.mjs";
import { WASM, recordFile } from "./files.mjs";

const live = JSON.parse(readFileSync(recordFile("live"), "utf8"));
const opened = await keep(live, WASM.stipend, (what, hash) =>
  console.log(`${what}\n  ${explorer("tx", hash)}`),
);
console.log(`${opened} of ${live.plan.paydays} paydays opened so far`);
