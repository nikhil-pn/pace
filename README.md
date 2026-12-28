# Pace

**A cash stipend that keeps up with food prices, on Stellar.**

[Live page](https://pace.exprmnts.fun) ·
[Feed contract](https://stellar.expert/explorer/testnet/contract/CAXGFPJKQWZDINR4DEVFHBBNMCKSHEKHN7QVANXRTKTLA4OUUMSDV2YC) ·
[Stipend contract](https://stellar.expert/explorer/testnet/contract/CA6CY3JX323SGHIXQ6UWLSIQTOWNXIWBIBPMTAWB6EDNW6KGODFC7YVC) ·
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

The stipend is not tied to our feed: it accepts any
[SEP-40](https://github.com/stellar/stellar-protocol/blob/master/ecosystem/sep-0040.md)
price oracle. A second programme runs on the same contract right now. It is a wage agreed
in euros and paid in test dollars every six hours, at live rates from
[Reflector](https://developers.stellar.org/docs/data/oracles/oracle-providers).

On [the page](https://pace.exprmnts.fun) you can:

- step through the 34 months and open every transaction,
- create a programme of your own and pay two paydays from it, without a wallet,
- change the limits and see what the same 34 months would have cost,
- recompute every recorded number in your browser.

## Who it is for

Teams that pay the same people again and again, and promised them a value and not only a
number:

- **Cash aid programmes**, whose fixed payment buys less while prices rise.
- **Employers and funds** that agree a wage or a grant in one currency and pay in another.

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
| `npm run verify` | Checks both recorded replays and the live programme. About 30 seconds. |
| `npm run page` | Serves the page at http://localhost:4173 |
| `npm test` | Tests the off-chain arithmetic |
| `cargo test` | Tests both contracts (Rust 1.96) |
| `npm run live -- programmes/euro-wage.json` | Starts a live programme from a settings file and rewrites `deployments/live.json` |
| `npm run keeper` | Opens the live programme's due paydays and pays everyone |
| `npm run replay -- ukraine` | Runs all 34 months on fresh contracts and rewrites `deployments/ukraine.json` |

The demo saves its throwaway keys in `.keys/`, which git ignores.

## Check our claims

`npm run verify` needs no keys. It reads both contracts, recomputes every median, spread,
verdict and payout from the CSV files in plain JavaScript, and compares.

| Replay | Rounds | Refused | On-chain values that match |
| --- | --- | --- | --- |
| Ukraine, monthly, 8 foods, 3 cities | 34 | 2 | 319 of 319 |
| Kochi, weekly, chicken, 3 grocery apps | 17 | 1 | 95 of 95 |

For the live programme it recomputes every amount from the prices the contract recorded.

It also checks that the deployed code has the same hash as the files in `wasm/`. Those
rebuild byte for byte from this source with Rust 1.96.0 and Stellar CLI 30.1.0:

```sh
rustup target add wasm32v1-none
stellar contract build && sha256sum target/wasm32v1-none/release/*.wasm wasm/*.wasm
```

Three transactions to start with, all from September 2024, when buckwheat cost 34.84 in
Kyiv and 26.46 in Lviv:

- [the feed refuses the round](https://stellar.expert/explorer/testnet/tx/398e7df3a9b19afd607674b727772c6d88aae6b2e1c54adc9e324bc7a48c90a8)
- [the stipend repeats the last amount](https://stellar.expert/explorer/testnet/tx/a40a18be724d08f784307f2041708506e2b43f821629fb57b1db1dba8d4d3cc0)
- [one person is paid](https://stellar.expert/explorer/testnet/tx/97cf6e77a36d9d108a617619408104365a67bc07a25be91670d633caf5e4d334)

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

One refused item means no basket price for the round. The feed implements SEP-40, so other
contracts can read it. Its settings are fixed when it is deployed, and it has no admin.

**Stipend.** The amount is `base × basket now ÷ basket at the start`, then the step
limit, then the floor and ceiling. The three steps after a payday are:

1. `open` fixes the amount and sets the money aside for everyone. Anyone may call it.
2. `claim` pays one person. Anyone may call it, but the money only goes to that person.
3. `close` ends the programme. The funder gets back only money that no open payday needs.

`open` asks for the price at the payday itself, never for the latest one, so nobody gains
by choosing when to call it. A price older than the programme allows does not count. If no
usable price comes, `open` repeats the last amount after a grace period. If the pot is too
low, `open` waits until someone adds money; `worst_case` tells the funder how much can
never run short.

**Keeper.** Anyone may call `open` and `claim`, so a [scheduled job](.github/workflows/keeper.yml)
without any secret key runs the live programme.

[docs/DESIGN.md](docs/DESIGN.md) explains the choices and lists what can still go wrong.

## What is real and what is not

- The food prices are real, published numbers, but the three reporters are test accounts
  that we run, so the food programme is a replay. Only the euro programme uses live prices,
  and it also pays test accounts.
- Reflector's testnet oracle answers for about the last 20 hours. A payday opened later than
  that repeats the last amount.
- All Ukraine prices come from one publisher, the World Food Programme, for three cities.
  They are not three independent organisations.
- The money is `tUAH` and `tUSD`, worthless test tokens. No aid programme uses Pace.
- The basket is our example, not an official one. Agencies usually set the amount from a
  wider gap analysis; Pace only scales it.
- The 25% limit is a choice. At 20% the same data would have had 10 refused months
  instead of 2.
- Reporters cannot be replaced after deployment. One silent or wildly wrong reporter
  causes a refusal; two dishonest ones out of three can move a median within the limit.
- The funder can close a programme early. Paydays already opened stay payable.
- Recipient addresses and amounts are public on chain. A real programme would need to
  solve that first.
- The contracts have 54 tests and no outside audit.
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
cli/                demo, replay, verify, live, keeper
programmes/         settings of the live programme
docs/               design notes
web/                the page
deployments/        contract ids and every transaction hash
```

## AI use

Built during Stellar Hacks: Full Orbit (14 to 30 December 2026) with Claude Code, which
wrote most of the code and text under our direction.

MIT licence.
