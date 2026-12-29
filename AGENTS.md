# Working on this repository

Pace pays people an amount that follows a price feed: two Soroban contracts, scripts that
replay and check them on Stellar testnet, and one page. Everything is testnet only.

## Where things are

| Path | What |
| --- | --- |
| `contracts/feed/src/lib.rs` | Reports, median, refusals, SEP-40 reads |
| `contracts/stipend/src/lib.rs` | Programmes, paydays, claims, closing |
| `contracts/stipend/src/amount.rs` | How much a payday pays: trigger, step, floor, ceiling |
| `contracts/stipend/src/places.rs` | Households, shares and what is promised to them |
| `lib/compute.mjs` | The same arithmetic in JavaScript, used to check the chain |
| `lib/stellar.mjs` | All network calls, with retries |
| `lib/live.mjs` | The live programme: opening and paying what is due |
| `cli/` | One small file for each `npm run` command |
| `web/` | The page. `npm run page` serves it at http://localhost:4173 |
| `deployments/` | Recorded contract ids and transactions, written by the scripts |

## Run

- Needs Node 22.12 or newer. No environment variables, no keys, no wallet.
- `npm ci && npm run demo`: fresh contracts on Stellar testnet, 12 paydays, then a check of
  every number. Two to four minutes.
- `npm run verify`: read-only check of the recorded programmes.
- `npm run attack`: attacks on fresh contracts, about five minutes. Run it after every change
  to the stipend contract.
- `PACE_RPC_URL` is optional and points at another testnet RPC server.

## Test

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --all --check`
- `npm test`, `npm run lint`, `npm run build`

## Change

- After changing a contract: `stellar contract build` (CLI 30.1.0, Rust 1.96.0), copy both
  files from `target/wasm32v1-none/release/` to `wasm/`, then `npm run replay -- ukraine`.
- `lib/compute.mjs` repeats the contracts' arithmetic on purpose. Change both, or `verify`
  fails.
- `lib/` runs in Node and in the browser: no file access there.
- Prices are integers in cents. Money has 7 decimals. Percentages are basis points.
- Do not edit files in `deployments/` by hand.
- A deployed contract cannot be changed. A new one gets a new id, so update the ids in
  `README.md` and `JUDGE.md` too.
- Keep README, JUDGE.md and the page in step with what the scripts print. State a limit
  rather than leave it out.
- Never commit `.keys/`: the scripts keep their throwaway testnet keys there.
- Read `docs/DESIGN.md` and `docs/ATTACKS.md` before changing how money or prices move.
