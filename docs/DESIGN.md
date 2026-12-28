# Design

Why the contracts are the way they are, and what can still go wrong.

## Money

- **Reserve, then claim.** `open` moves the whole payday out of `free` before anyone is
  paid. Each person then claims alone, so one frozen or closed account cannot block the
  others.
- **All or nobody.** If the pot cannot cover everyone, `open` fails and nothing changes.
  First come, first served would be worse.
- **Leaving takes notice.** `close`, and `set_shares` with fewer shares, take effect after the
  `notice` paydays agreed at the start. `close` keeps enough for those paydays at the
  ceiling, and `create` refuses a deposit that does not cover them. Nobody can be dropped the
  day before they are paid.
- **More shares cannot eat the promise.** Shares can only be raised while the pot covers the
  notice paydays of everyone, the new shares included, and not at all once a programme is
  ending. Otherwise a funder could add their own accounts and be paid the locked money.
- **An ending programme shares what is left.** Nobody will top it up, so if the pot is short
  each share gets the same part. While a programme runs, a short pot makes the payday wait.
- **The exact amount must arrive.** All programmes share one contract balance per token, so a
  token that takes a fee is refused.
- The random tests in `contracts/stipend/src/test_random.rs` run whole histories and check
  after every step that the balance equals `free` plus what opened paydays still owe.

## Prices

- **Nobody can pick the price.** `open` is public, so it asks the feed for the payday's own
  timestamp, never for "the latest". Waiting for a better rate changes nothing.
- **Any SEP-40 oracle works.** Only `price(asset, timestamp)` is needed. The optional
  `settled(timestamp)` lets a feed say "refused" at once; without it the grace time decides.
- **Old prices do not count.** `max_price_age` limits how old a price may be on the payday,
  and a price from after the payday is ignored.
- **A broken oracle cannot lock money.** Calls to the feed may fail. After `grace` the last
  amount is paid again. The caller cannot fake such a failure: Soroban does not let a
  contract catch a missing footprint or an empty budget
  (`HostError::is_recoverable` in `soroban-env-host`).
- **Refuse, do not guess.** One refused item means no basket price. A basket without
  buckwheat would look cheaper and pay people less.

## Limits on the amount

`base × price ÷ start price`, then the trigger, then the step limit, then floor and ceiling.
The order matters: floor and ceiling are promises, so they come last. A big jump is spread
over several paydays instead of being lost, because each payday aims at the full target again.

**Why a trigger.** Agencies say very frequent revisions are a burden, because each one must be
approved and explained. The Global Food Security Cluster recommends a threshold, counted from
the last change. On the 34 Ukraine months, starting at 3,600:

| Trigger | Step limit | Changes | Extra per person | Food bought in the worst month |
| --- | --- | --- | --- | --- |
| none | 5% | 28 | 22,629 | 100% |
| **5%** | **10%** | **6** | **21,744** | **96%** |
| 10% | 15% | 3 | 19,885 | 92% |
| 20% | 25% | 1 | 13,826 | 85% |

The planner on the page recalculates this for other limits.

A refused first payday pays `base`, and the first accepted price becomes the start, unless the
terms name a start price.

## People and shares

A recipient has shares: 4 for a household of four, or 10,000 for an account that pays 10,000
people. Each change ends one entry in `places` and starts another, so a payday that was
already opened keeps the shares it was opened with.

## What can still go wrong

| Risk | What happens | What is missing |
| --- | --- | --- |
| Two of three reporters agree to lie | They move the median by up to the spread limit; the step limit slows it | More reporters, or bonds |
| One reporter goes silent for good | Every round is refused and the last amount repeats | A way to replace a reporter |
| The first price is wrong | Every later amount is measured against it | Averaging the first rounds |
| The funder stops funding | Paydays wait with `PotTooLow`, and the notice may no longer be covered | Nothing on chain can fix this; `guaranteed` shows it |
| The token issuer freezes a person | That claim fails and stays claimable | Outside this contract |
| Storage expires after months without use | Entries can be restored by anyone who pays for it | A keeper that extends them |
| Amounts and addresses are public | Anyone can see who is paid | Private payments, or one disbursement account as the recipient |
| One disbursement account is the recipient | People must trust its owner to pass the money on | Outside this contract |

There is no admin key and no upgrade path in either contract.

## Sizes

At most 120 paydays, 100 recipients at the start and 150 entries with later changes. A
recipient has up to 10,000 shares, which is also the most rows the Stellar Disbursement
Platform takes. A feed has at most 16 items and 9 reporters. The tests run the largest
programme under the network's own resource limits.
