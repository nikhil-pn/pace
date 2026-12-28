# Attacks

What we tried against our own contracts, what worked, and what stops it now.

## Two attacks that worked

Both worked, in a test, against the first version of the stipend contract, whose code we had
already deployed on testnet. We found them by asking what a dishonest funder or a broken
oracle could do. Then we changed the contract and turned each attack into a test that fails
if it ever works again.

**1. The funder leaves one second before payday.** `close` gave back all money that no
opened payday needed. A funder could wait until just before a payday, close, and take 100%.
Nobody was paid, and nobody had been warned.

Now a programme has a **notice**: closing, removing a household or cutting its shares only
takes effect that many paydays later. The money for those paydays stays locked at the
highest amount they could need. `create` refuses a deposit that does not cover them.
Test: `ending_a_programme_one_second_before_payday_still_pays_the_notice`.

**2. One absurd price blocks every payday for ever.** With a start price of 1 and a later
price near the largest number an oracle can return, the multiplication overflowed. `open`
returned an error, and kept returning it however long people waited.

Now a price too large to calculate with counts as no price, so the last amount is paid again
after the grace time.
Test: `an_absurd_price_counts_as_no_price_and_cannot_block_a_payday`.

A third problem was found in review, not by an attack: a token that charges a fee on every
transfer would have delivered less than the contract booked, and other programmes with the
same token would have paid the difference. `fund` and `create` now check that the exact
amount arrived. Test: `a_token_that_delivers_less_than_it_says_is_refused`.

## Attacks on testnet

`npm run attack` deploys fresh contracts and plays a stranger, a lying reporter and a
dishonest funder against them. It exits with an error if any attack works. Our run is
recorded in [`deployments/attacks.json`](../deployments/attacks.json).

| Who | Attack | What happened |
| --- | --- | --- |
| Stranger | Posts a price in a reporter's name | [Failed on chain: the signature is missing](https://stellar.expert/explorer/testnet/tx/d289356d6638557d8b67eb2409db3248c2a736f3bf363776968d6b7876b794d5) |
| Stranger | Posts a price in their own name | Refused: `NotReporter` |
| Reporter | Changes an answer after the round | Refused: `RoundClosed` |
| Stranger | Claims money for themselves | Refused: `NotRecipient` |
| Two strangers | Claim the same payment at the same moment | [1 of 2 failed on chain, the person has 100.00](https://stellar.expert/explorer/testnet/tx/79c27ec60d99ba66abaae517e798af61117654d800383c098256095301694e2f) |
| Stranger | Claims somebody else's payment | [The payment went to its owner, who has 200.00](https://stellar.expert/explorer/testnet/tx/61040ff9cd8d00c307d3c8d24b2c6cfa1045d98e22ae2409f7d0cdd22e4193e9) |
| One reporter of three | Posts three times the real price | Feed refused: everyone gets 100.00 again |
| All reporters together | Post a thousand times the real price | Step limit: the payment rises to 110.00 and no further |
| Stranger | Ends somebody else's programme | [Failed on chain: the signature is missing](https://stellar.expert/explorer/testnet/tx/6d22bd3ebadb0b53a17e6b50645a47bf8d8eaa054d3539f89b241ca4edaf2130) |
| Funder | Removes a family just before they are paid | [The removal starts at payday 6; paydays 4 and 5 stay theirs](https://stellar.expert/explorer/testnet/tx/940d3613299f871095149528fa284ebdb26109d243fa7b444b1a64e43d2d6a4e) |
| Funder | Adds their own account with 10,000 shares to empty the pot | Refused: `PotTooLow` |
| Funder | Ends the programme just before a payday | [Gets 420.00 of 1320.00; two more paydays stay covered](https://stellar.expert/explorer/testnet/tx/b27119d7d711e90d8b6d0c38cc024760a035666054e9ece8dc6c1da2b1243f1f) |
| Funder | Ends it a second time to get the rest | [Gets 0.00](https://stellar.expert/explorer/testnet/tx/dd97e382b7bbd87470726cd3c4bbeb59acceb967bda832093892e117e349a3a9) |
| Funder | Adds their own account while the programme ends | Refused: `Closing` |
| Stranger | Opens a payday after the end | Refused: `Finished` |
| Accounting | After everything above | Person 510.00, family 1020.00, funder 8470.00, contract 0.00 |
| Stranger | Opens a payday one day early | Refused: `TooEarly` |

Refusals without a link were refused by the network's simulation, so nothing was sent. The
linked failures were sent on purpose and failed on chain.

## Attacks in the tests

| Attack | Test |
| --- | --- |
| The funder adds their own accounts to eat up the money locked for the notice | `a_funder_cannot_add_people_to_eat_up_the_guaranteed_money`, `nobody_can_join_a_programme_that_is_ending` |
| The funder cuts a household twice to shorten the first notice | `a_second_cut_cannot_shorten_the_notice_of_the_first` |
| Someone waits with opening a payday to get a better price | `never_uses_a_price_from_after_the_payday`, `an_undecided_round_cannot_be_used_to_freeze_the_amount` |
| The oracle fails, answers late, or answers for the wrong time | all of `test_any_oracle.rs` |
| Someone claims twice, or claims a payday that is not open | `nobody_is_paid_twice`, `strangers_and_unopened_paydays_get_nothing` |
| Any order of funding, opening, claiming, cutting and closing | `test_random.rs`: after every step the balance equals what is free plus what is owed, and nobody lost a payday they could count on |

## Are the tests any good?

We ran [cargo-mutants](https://mutants.rs) 27.1.0, which breaks the contracts on purpose, one
small change at a time, and checks that a test notices.

It made 363 changes. 31 did not compile. Of the other 332, the tests caught 328, and one more
after we added a test for it. The three that are left:

- In `create` and `close`, "more than 0" can become "0 or more". The only difference is a
  transfer of 0, so there is nothing to test.
- In the feed, the point at which a stored round gets its 90 days renewed can move. The
  tests check that a new round starts with 90 days, not when they are renewed.

The first run missed 19. Nine tests were written from that list. The random test was left out
of these runs because it is slow.

## Known flaws in what we depend on

Checked on 28 December 2026. `npm audit` finds none; the Stellar SDK asks for an `axios`
release with two known flaws, so `package.json` picks a newer one. Four Rust packages have an
open advisory (`chrono`, `crypto-bigint`, `curve25519-dalek`, `paste`). All four belong to the
simulator that runs the tests, and none is part of the deployed contracts.

## What still works against Pace

- **Two of three reporters who agree to lie** can move a median within the spread limit. All
  three together can push the payment to its ceiling, one step a month.
- **One reporter can always cause a refusal**, or skip ahead with a newer round so that an
  older one can no longer be settled. People then get the last amount again, not less.
- **A funder can stop adding money.** The notice is only locked when the programme is
  created, when shares are raised, and when it ends. In between, a payday uses up the pot like
  any other.
- **A token issuer can freeze or claw back** a token that allows it, also from the contract.
- **The page trusts one RPC server.** Set `PACE_RPC_URL` and run `npm run verify` to ask
  another one.
