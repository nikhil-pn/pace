# Working on this repository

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
- Read `docs/DESIGN.md` and `docs/ATTACKS.md` before changing how money or prices move.
