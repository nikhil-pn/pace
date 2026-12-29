# Pace

**A cash stipend that keeps up with food prices, on Stellar.**

[Live page](https://pace.exprmnts.fun) ·
[Video, 1:41](https://youtu.be/v9YAuDVe2Ro) ·
[Feed contract](https://stellar.expert/explorer/testnet/contract/CBMWG4HQ4B5OWHCFELQW2YPA6C4DTJ5BFTFXHWSK37RI6EVMVZFUUH3I) ·
[Stipend contract](https://stellar.expert/explorer/testnet/contract/CA6J2NONE4UN4LR5TZDQSVZ6HPYS23F7FL33DIQKCPBDVNGBDKLCPKIH) ·
testnet only

[![The page: the payment rises in six steps while a fixed payment stays at 3,600](docs/page.png)](https://pace.exprmnts.fun)

A fixed cash payment buys less food every time prices rise. Pace is two Soroban
contracts that fix this:

- **Feed** takes prices from several named reporters and publishes one basket price. If
  the reporters disagree too much, or one is late or missing, it publishes no price and
  says why.
- **Stipend** pays households on set dates. The amount follows the basket once it is 5% off,
  inside a floor, a ceiling and a monthly step limit that the funder chose at the start.
  When the feed refuses, it repeats the last amount. A funder who wants to stop still pays
  the notice they agreed to, and the contract holds that money.

We replayed 34 real months of food prices from Kyiv, Lviv and Odesa on testnet. The basket
rose 42%. The payment changed only 6 times, from 3,600 to 5,077 a person, and each person
received 21,744 more than a fixed 3,600 a month would have given them.

The stipend is not tied to our feed: it accepts any
[SEP-40](https://github.com/stellar/stellar-protocol/blob/master/ecosystem/sep-0040.md)
price oracle. A second programme runs on the same contract right now. It is a wage agreed
in euros and paid in test dollars every six hours, at live rates from
[Reflector](https://developers.stellar.org/docs/data/oracles/oracle-providers).

On [the page](https://pace.exprmnts.fun) you can:

- step through the 34 months and open every transaction,
- create a programme of your own and pay two paydays from it, without a wallet,
- change the limits and see what the same 34 months would have cost,
- turn a payday into a payout file for thousands of people,
- recompute every recorded number in your browser.

## Who it is for

Teams that pay the same people again and again, and promised them a value and not only a
number:

- **Cash aid programmes**, whose fixed payment buys less while prices rise.
- **Employers and funds** that agree a wage or a grant in one currency and pay in another.

Aid agencies already collect prices from several sellers and take medians. Changing the
amount is the hard part, and their own guidance describes both ways to get it wrong:

| What agencies say | What Pace does |
| --- | --- |
| Revisions tend to "be delayed or approached with reluctance rather than becoming a regular and expected component of the response" ([JMMI guidance 2025, page 20](https://marketsincrises.net/wp-content/uploads/2025/08/REACH-Joint-Market-Monitoring-Initiative-JMMI-Guidance-Document-V1-2025.pdf)) | The rule is agreed once and applies on every payday |
| Implementers "struggle with very frequent revisions of transfer values" ([CALP learning brief on inflation, page 5](https://data.unhcr.org/fr/documents/download/103613)) | A 5% trigger: 6 changes in 34 months. Following every movement would have taken 28 and paid people only 4% more extra money |
| "it is better to use thresholds or triggers related to price increases", counted "since the moment the transfer value was last modified" ([Global Food Security Cluster FAQ, 2023](https://www.calpnetwork.org/wp-content/uploads/2023/12/gfsc_inflation_faq_final.pdf)) | The trigger is counted from the last amount, on chain |

Stellar already carries this kind of money: UNHCR has paid people in Ukraine
[over Stellar](https://stellar.org/case-studies/unhcr) with the open-source
[Stellar Disbursement Platform](https://github.com/stellar/stellar-disbursement-platform-backend).
Pace fits in front of it: the platform's account is the one recipient on chain, with a share
per person, and `npm run sdp` writes the upload file for that payday. The people stay off
chain. Pace has no link to UNHCR or its programme.

## Run it

You need Node 22.12 or newer. No wallet, no keys, no environment variables.

```sh
git clone https://github.com/nikhil-pn/pace && cd pace
npm ci
npm run demo
```

`npm run demo` creates throwaway accounts on testnet, deploys both contracts, replays the
first 12 months, pays three households every month, closes the programme, and then checks
every number on chain against the price file. It takes two to four minutes and prints an
explorer link.

| Command | What it does |
| --- | --- |
| `npm run verify` | Checks both recorded replays and the live programme. About 30 seconds. |
| `npm run page` | Serves the page at http://localhost:4173 |
| `npm run attack` | Plays a stranger, a lying reporter and a dishonest funder against fresh contracts |
| `npm run sdp -- programmes/people.example.csv` | Writes a payout file for the Stellar Disbursement Platform |
| `npm test` | Tests the off-chain arithmetic |
| `cargo test` | Tests both contracts (Rust 1.96) |
| `npm run live -- programmes/euro-wage.json` | Starts a live programme from a settings file and rewrites `deployments/live.json` |
| `npm run keeper` | Opens the live programme's due paydays and pays everyone |
| `npm run replay -- ukraine` | Runs all 34 months on fresh contracts and rewrites `deployments/ukraine.json` |

The demo saves its throwaway keys in `.keys/`, which git ignores.

## Check our claims

`npm run verify` needs no keys. It reads both contracts, recomputes every median, spread,
verdict and payout from the CSV files in plain JavaScript, and compares. It also reads each
household's token balance, so it checks that the money arrived.

| Replay | Rounds | Refused | On-chain values that match |
| --- | --- | --- | --- |
| Ukraine, monthly, 8 foods, 3 cities | 34 | 2 | 323 of 323 |
| Kochi, weekly, chicken, 3 grocery apps | 17 | 1 | 95 of 95 |

For the live programme it recomputes every amount from the prices the contract recorded.

It also checks that the deployed code has the same hash as the files in `wasm/`. Those
rebuild byte for byte from this source with Rust 1.96.0 and Stellar CLI 30.1.0:

```sh
rustup target add wasm32v1-none
stellar contract build && sha256sum target/wasm32v1-none/release/*.wasm wasm/*.wasm
```

Four transactions to start with. In September 2024 buckwheat cost 34.84 in Kyiv and 26.46 in
Lviv; in November the basket was 7.6% above the start:

- [September: the feed refuses the round](https://stellar.expert/explorer/testnet/tx/5616d43930823b8b4cae25f68acc9f2fa5d4baa9728489c4edfebacc0658ddea)
- [September: the stipend repeats the last amount](https://stellar.expert/explorer/testnet/tx/a5353aae691610bb0cc3213ef86a05b2394ac394858663695c33ac557e96aafa)
- [November: the first raise, to 3,874.64 a person](https://stellar.expert/explorer/testnet/tx/6bd6a7e619a58df15f282aa0db591dad9c4eef7683af7117aabeb816a46f2e19)
- [November: a household of four is paid](https://stellar.expert/explorer/testnet/tx/0d7a65082be2d4c758137818f4e7e9687f0e01981009b99ca6f361225df35e26)

Every other transaction hash is in [`deployments/`](deployments).

## How it works

```mermaid
flowchart LR
  A[Kyiv reporter] --> F
  B[Lviv reporter] --> F
  C[Odesa reporter] --> F
  F["Feed<br/>median, or a refusal with a reason"] --> S
  M[Funder] -->|terms and deposit| S
  S["Stipend<br/>trigger, limits, notice"] --> P[Each household]
  S -.->|or one account and a payout file| D[Stellar Disbursement Platform]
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

**Stipend.** For each payday the contract works out `base × basket now ÷ basket at the
start`. If that is less than the trigger away from the last amount, nothing changes.
Otherwise the amount moves there, held back by the step limit, the floor and the ceiling.
Every household gets the amount times its shares.

1. `open` fixes the amount and sets the money aside for everyone. Anyone may call it.
2. `claim` pays one household. Anyone may call it, but the money only goes to that household.
3. `set_shares` lets the funder add, change or remove a household. More shares count from the
   next payday, fewer only after the notice.
4. `close` ends the programme after the notice. The funder gets back only money that not
   even the ceiling can need until then.

`open` asks for the price at the payday itself, never for the latest one, so nobody gains
by choosing when to call it. A price older than the programme allows does not count. If no
usable price comes, `open` repeats the last amount after a grace period. If the pot is too
low, `open` waits until someone adds money. `worst_case` tells the funder how much can never
run short, and `guaranteed` tells everyone how much the funder cannot take back.

**Keeper.** Anyone may call `open` and `claim`, so the live programme needs no secret key:
`npm run keeper` opens what is due and pays everyone. A timer on our own machine runs it after
every payday. If that machine stops, anyone can run the same command.

[docs/DESIGN.md](docs/DESIGN.md) explains the choices, and [docs/ATTACKS.md](docs/ATTACKS.md)
lists what we tried against them, including two attacks that worked on our first version.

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
- The notice protects people only as far as the pot reaches. It is locked when a programme
  starts, when shares are raised and when the programme ends; a funder can still stop adding
  money, and then paydays wait.
- The Disbursement Platform's own code accepts our payout files, up to 10,000 people
  ([how we checked](docs/DISBURSEMENT.md)). We have not sent a disbursement with one.
- Addresses and amounts of on-chain recipients are public. Paying through one disbursement
  account avoids that, but people then have to trust the account's owner to pass the money on.
- The contracts have 81 tests and no outside audit.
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
cli/                demo, replay, verify, attack, live, keeper, sdp
programmes/         settings of the live programme, an example list of people
docs/               design notes, attacks, paying through the Disbursement Platform
web/                the page
deployments/        contract ids and every transaction hash
```

## AI use

Built during Stellar Hacks: Full Orbit (14 to 30 December 2026) with Claude Code, which
wrote most of the code and text under our direction. [AI.md](AI.md) says what exactly.

## More to read

| File | For |
| --- | --- |
| [JUDGE.md](JUDGE.md) | Checking each statement about Pace |
| [docs/DESIGN.md](docs/DESIGN.md) | Why it works the way it does |
| [docs/ATTACKS.md](docs/ATTACKS.md) | What we tried to break, and what still works against it |
| [docs/DISBURSEMENT.md](docs/DISBURSEMENT.md) | Paying through the Stellar Disbursement Platform |
| [AGENTS.md](AGENTS.md) | Changing the code, for people and coding agents |
| [AI.md](AI.md) | What AI wrote |

MIT licence.
