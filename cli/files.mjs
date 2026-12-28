// Everything the command line tools read from this repository.
import { readFileSync } from "node:fs";

import { parseRounds } from "../lib/datasets.mjs";

const at = (path) => new URL(`../${path}`, import.meta.url);

export const loadRounds = (dataset) =>
  parseRounds(dataset, readFileSync(at(dataset.file), "utf8"));

export const WASM = {
  feed: readFileSync(at("wasm/pace_feed.wasm")),
  stipend: readFileSync(at("wasm/pace_stipend.wasm")),
};

export const recordFile = (name) => at(`deployments/${name}.json`);
