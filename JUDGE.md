# Checking this project

How to check each thing we say about Pace. Everything runs on Stellar testnet and needs no
wallet, key or account: Node 22.12 or newer is enough.

## In a browser

The [video](https://youtu.be/v9YAuDVe2Ro) shows the idea and the page in 1 minute 41 seconds.

<https://pace.exprmnts.fun>

- "Create and pay" runs two paydays of a new programme from your browser, at live exchange
  rates.
- "Compare with the chain" recomputes every recorded number.

## In a terminal

```sh
git clone https://github.com/nikhil-pn/pace && cd pace
npm ci
npm run demo      # new contracts, 12 paydays, then a check of every number: 2 to 4 minutes
npm run verify    # the recorded programmes, read only: about 30 seconds
npm run attack    # 16 attacks on new contracts: about 5 minutes
```

Each command exits with an error if something does not match. The network is a public
testnet: scripts retry, and a slow connection makes them slower.

## What we say, and where to check it

| Statement | Check |
| --- | --- |
| Both contracts run on testnet, with the code in this repository | [Feed](https://stellar.expert/explorer/testnet/contract/CBMWG4HQ4B5OWHCFELQW2YPA6C4DTJ5BFTFXHWSK37RI6EVMVZFUUH3I), [stipend](https://stellar.expert/explorer/testnet/contract/CA6J2NONE4UN4LR5TZDQSVZ6HPYS23F7FL33DIQKCPBDVNGBDKLCPKIH). `npm run verify` compares the code hashes; "Check our claims" in the [README](README.md#check-our-claims) shows how to rebuild them |
| The replay uses real prices | `data/build_ukraine.py` cuts `data/ukraine.csv` out of the public file of the World Food Programme |
| 34 months, 2 refused, 6 changes of the amount | `npm run verify`, or the table on the page |
| The money reached the households | `npm run verify` reads their token balances |
| A programme follows a live oracle, and anyone can open its paydays | [`deployments/live.json`](deployments/live.json), then `npm run keeper`: it opens what is due and needs no key |
| A funder who leaves still pays the notice | `npm run attack`, or [the recorded run](docs/ATTACKS.md) |
| The Stellar Disbursement Platform accepts our payout files | [docs/DISBURSEMENT.md](docs/DISBURSEMENT.md) has the test to run against its code |
| The contracts are tested | `cargo test` (Rust 1.96) |

## What to know before you start

- The food programme is a replay. Its reporters and households are test accounts of ours.
- The money is worthless test tokens, and no aid programme uses Pace.
- The README lists [what is real and what is not](README.md#what-is-real-and-what-is-not).
- [AI.md](AI.md) says what AI wrote.
