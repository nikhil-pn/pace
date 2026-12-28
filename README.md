# Pace

**A cash stipend that keeps up with food prices, on Stellar.**

[Live page](https://nikhil-pn.github.io/pace/) ·
[Feed contract](https://stellar.expert/explorer/testnet/contract/CCFGFPKBUJI6EQ2HQTMEITXK6UMASURXYSFR4QNZR4ERZOCYS5WL34AL) ·
[Stipend contract](https://stellar.expert/explorer/testnet/contract/CBZALFSA6FUVIQF2TH7LUJMS23UFA27NME6RQ4UYZJNTDJBX3P2KKJ5G) ·
testnet only

A fixed cash payment buys less food every time prices rise. Pace is two Soroban
contracts that fix this:

- **Feed** takes prices from several named reporters and publishes one basket price. If
  the reporters disagree too much, or one is late or missing, it publishes no price and
  says why.
- **Stipend** pays a group of people on set dates. The amount follows the basket, inside
  a floor, a ceiling and a monthly step limit that the funder chose at the start. When
  the feed refuses, it repeats the last amount.

We replayed 34 real months of food prices from Kyiv, Lviv and Odesa on testnet. The
basket rose 42%. The payment went from 3,600 to 5,101, and each person received 22,629
more than a fixed 3,600 a month would have given them.

## Who it is for

Teams that pay the same people every month: cash aid programmes, and any employer or
fund that promises a living amount.

Aid agencies already collect prices from several sellers and take medians. Changing the
amount is the slow part. The 2025 guidance of the Joint Market Monitoring Initiative
([page 20](https://marketsincrises.net/wp-content/uploads/2025/08/REACH-Joint-Market-Monitoring-Initiative-JMMI-Guidance-Document-V1-2025.pdf))
says important revisions can "be delayed or approached with reluctance rather than
becoming a regular and expected component of the response". Pace makes the revision part
of the payment.

Stellar already carries this kind of money: UNHCR has paid people in Ukraine
[over Stellar](https://stellar.org/case-studies/unhcr). Pace has no link to that
programme.

## Run it

You need Node 22.12 or newer. No wallet, no keys, no environment variables.

```sh
git clone https://github.com/nikhil-pn/pace && cd pace
npm ci
npm run demo
```

`npm run demo` creates throwaway accounts on testnet, deploys both contracts, replays the
first 12 months, pays three people every month, closes the programme, and then checks
every number on chain against the price file. It takes two to four minutes and prints an
explorer link.

| Command | What it does |
| --- | --- |
| `npm run verify` | Checks the two recorded replays against the public data. About 30 seconds. |
| `npm run page` | Serves the page at http://localhost:4173 |
| `npm test` | Tests the off-chain arithmetic |
| `cargo test` | Tests both contracts (Rust 1.96) |
| `npm run replay -- ukraine` | Runs all 34 months on fresh contracts and rewrites `deployments/ukraine.json` |

The demo saves its throwaway keys in `.keys/`, which git ignores.

## Check our claims

`npm run verify` needs no keys. It reads both contracts, recomputes every median, spread,
verdict and payout from the CSV files in plain JavaScript, and compares.

| Replay | Rounds | Refused | On-chain values that match |
| --- | --- | --- | --- |
| Ukraine, monthly, 8 foods, 3 cities | 34 | 2 | 319 of 319 |
| Kochi, weekly, chicken, 3 grocery apps | 17 | 1 | 95 of 95 |

It also checks that the deployed code has the same hash as the files in `wasm/`. Those
rebuild byte for byte from this source with Rust 1.96.0 and Stellar CLI 30.1.0:

```sh
rustup target add wasm32v1-none
stellar contract build && sha256sum target/wasm32v1-none/release/*.wasm wasm/*.wasm
```

Three transactions to start with, all from September 2024, when buckwheat cost 34.84 in
Kyiv and 26.46 in Lviv:

- [the feed refuses the round](https://stellar.expert/explorer/testnet/tx/9118b2be0ca2026b263ba91c0d724dd5f0212b8ffaf17ad007abd6e50efef2ac)
- [the stipend repeats the last amount](https://stellar.expert/explorer/testnet/tx/a2a41d664685b9baebb40593a632d16bfdbd3082854754698867835b5c072afd)
- [one person is paid](https://stellar.expert/explorer/testnet/tx/e3fdc0a4859cedf682bda9d047bf5fcfc1bff80ea19e55fc231ba67ed278aaf8)

Every other transaction hash is in [`deployments/`](deployments).

## How it works

```mermaid
flowchart LR
  A[Kyiv reporter] --> F
  B[Lviv reporter] --> F
  C[Odesa reporter] --> F
  F["Feed<br/>median, or a refusal with a reason"] --> S
  M[Funder] -->|terms and deposit| S
  S["Stipend<br/>floor, ceiling, step limit"] --> P[Each person]
```

**Feed.** Each reporter posts every price of a round once. When all have reported, or the
time window ends, anyone can call `settle`. Each item gets a verdict:

| Verdict | Meaning |
| --- | --- |
| Accepted | The median is used |
| Missing | Too few reporters gave a price |
| Stale | A price was seen too long ago |
| Spread | Highest minus lowest is more than 25% of the median |

One refused item means no basket price for the round. The feed implements the
[SEP-40](https://github.com/stellar/stellar-protocol/blob/master/ecosystem/sep-0040.md)
oracle interface, so other contracts can read it. Its settings are fixed when it is
deployed, and it has no admin.

**Stipend.** The amount is `base × basket now ÷ basket at the start`, then the step
limit, then the floor and ceiling. The three steps after a payday are:

1. `open` fixes the amount and sets the money aside for everyone. Anyone may call it.
2. `claim` pays one person. Anyone may call it, but the money only goes to that person.
3. `close` ends the programme. The funder gets back only money that no open payday needs.

If the feed never answers, `open` repeats the last amount after a grace period. If the
pot is too low, `open` waits until someone adds money; `worst_case` tells the funder how
much can never run short.

## What is real and what is not

- The prices are real, published numbers. The three reporters are test accounts that we
  run, so this is a replay, not a live service.
- All Ukraine prices come from one publisher, the World Food Programme, for three cities.
  They are not three independent organisations.
- The money is `tUAH`, a worthless test token. No aid programme uses Pace.
- The basket is our example, not an official one. Agencies usually set the amount from a
  wider gap analysis; Pace only scales it.
- The 25% limit is a choice. At 20% the same data would have had 10 refused months
  instead of 2.
- Reporters cannot be replaced after deployment. One silent or wildly wrong reporter
  causes a refusal; two dishonest ones out of three can move a median within the limit.
- The funder can close a programme early. Paydays already opened stay payable.
- Recipient addresses and amounts are public on chain. A real programme would need to
  solve that first.
- The contracts have 46 tests and no outside audit.
- Stellar resets its testnet a few times a year. After a reset the recorded contracts are
  gone, and `npm run demo` still works.

## Data

- `data/ukraine.csv`: [WFP food prices for Ukraine](https://data.humdata.org/dataset/wfp-food-prices-for-ukraine),
  via HDX, CC BY-IGO. Cut to eight foods and three cities by `data/build_ukraine.py`.
- `data/kochi.csv`: our own log of three grocery apps in Kochi, India, reduced to weekly
  medians per app by `data/build_kochi.py`. The apps are not named.

## Layout

```
contracts/feed      median, refusals, SEP-40
contracts/stipend   amounts, paydays, claims
lib/                price arithmetic and chain access, shared by Node and the page
cli/                demo, replay, verify
web/                the page
deployments/        contract ids and every transaction hash
```

## AI use

Built during Stellar Hacks: Full Orbit (14 to 30 December 2026) with Claude Code, which
wrote most of the code and text under our direction.

MIT licence.
