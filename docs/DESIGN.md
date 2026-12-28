# Design

Why the contracts are the way they are, and what can still go wrong.

## Money

- **Reserve, then claim.** `open` moves the whole payday out of `free` before anyone is
  paid. Each person then claims alone, so one frozen or closed account cannot block the
  others.
- **All or nobody.** If the pot cannot cover everyone, `open` fails and nothing changes.
  First come, first served would be worse.
- **Closing cannot take back a promise.** `close` returns `free` only.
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

`base × price ÷ first price`, then the step limit, then floor and ceiling. The order
matters: floor and ceiling are promises, so they come last. A big jump is spread over
several paydays instead of being lost, because each payday aims at the full target again.

A refused first payday pays `base`, and the first accepted price becomes the start.

## What can still go wrong

| Risk | What happens | What is missing |
| --- | --- | --- |
| Two of three reporters agree to lie | They move the median by up to the spread limit; the step limit slows it | More reporters, or bonds |
| One reporter goes silent for good | Every round is refused and the last amount repeats | A way to replace a reporter |
| The first price is wrong | Every later amount is measured against it | Averaging the first rounds |
| The funder stops funding | Paydays wait with `PotTooLow` | Nothing on chain can fix this |
| The token issuer freezes a person | That claim fails and stays claimable | Outside this contract |
| Storage expires after months without use | Entries can be restored by anyone who pays for it | A keeper that extends them |
| Amounts and addresses are public | Anyone can see who is paid | Private payments |

There is no admin key and no upgrade path in either contract.

## Sizes

At most 100 people and 120 paydays in a programme, 16 items and 9 reporters in a feed. The
tests run the largest programme under the network's own resource limits.
