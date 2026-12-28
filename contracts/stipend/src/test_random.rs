//! Random programmes and random histories. Whatever happens, the limits hold and
//! every unit of money is accounted for.

use super::test::{day, Setup, BASE, GRACE, UNIT};
use super::*;
use proptest::prelude::*;
use soroban_sdk::testutils::Ledger as _;

#[derive(Clone, Debug)]
enum Step {
    /// All reporters post this price for the next payday, which is then opened.
    Price(i128),
    /// Reporters disagree, so the feed refuses the next payday.
    Refuse,
    /// Nobody posts anything until the grace time is over.
    Silence,
    Claim(u32, u32),
    Fund(i128),
    Close,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => (1i128..5_000).prop_map(Step::Price),
        1 => Just(Step::Refuse),
        1 => Just(Step::Silence),
        5 => (0u32..4, 0u32..2).prop_map(|(payday, who)| Step::Claim(payday, who)),
        1 => (1i128..5_000).prop_map(|whole| Step::Fund(whole * UNIT)),
        1 => Just(Step::Close),
    ]
}

/// Money the contract still owes for opened paydays.
fn owed(s: &Setup, id: u32) -> i128 {
    (0..4)
        .filter_map(|n| s.stipend.payday(&id, &n).map(|payday| (n, payday)))
        .map(|(n, payday)| {
            let unpaid = s
                .people
                .iter()
                .filter(|person| !s.stipend.is_paid(&id, &n, person))
                .count();
            payday.amount * unpaid as i128
        })
        .sum()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 96, ..ProptestConfig::default() })]

    #[test]
    fn money_is_never_lost_or_made(
        deposit in 0i128..60_000,
        steps in prop::collection::vec(step(), 1..24),
    ) {
        let s = Setup::new();
        let id = s.stipend.create(&s.terms(), &(deposit * UNIT));
        let terms = s.terms();
        let total = s.token.balance(&s.funder) + deposit * UNIT;
        for step in steps {
            let next = s.stipend.state(&id).unwrap().opened;
            let n = u64::from(next);
            let before = s.stipend.state(&id).unwrap();
            match step {
                Step::Price(_) | Step::Refuse if next < 4 => {
                    // A round that is already settled stays as it was.
                    if !s.feed.settled(&day(n)) && s.env.ledger().timestamp() <= day(n) {
                        let prices = match step {
                            Step::Price(p) => [p; 3],
                            _ => [100, 200, 400],
                        };
                        s.quotes(n, prices);
                    }
                    let _ = s.stipend.try_open(&id);
                }
                Step::Silence if next < 4 => {
                    let late = day(n).max(before.last_opened_at) + GRACE;
                    let now = s.env.ledger().timestamp();
                    s.env.ledger().set_timestamp(now.max(late));
                    let _ = s.stipend.try_open(&id);
                }
                Step::Claim(payday, who) => {
                    let _ = s.stipend.try_claim(&id, &payday, &s.person(who));
                }
                Step::Fund(amount) => {
                    let _ = s.stipend.try_fund(&id, &s.funder, &amount);
                }
                Step::Close => {
                    let _ = s.stipend.try_close(&id);
                }
                _ => {}
            }

            let state = s.stipend.state(&id).unwrap();
            let pot = s.token.balance(&s.stipend.address);
            prop_assert!(state.free >= 0);
            prop_assert_eq!(pot, state.free + owed(&s, id));
            let people: i128 = s.people.iter().map(|p| s.token.balance(&p)).sum();
            prop_assert_eq!(pot + people + s.token.balance(&s.funder), total);

            if state.opened > next {
                let payday = s.stipend.payday(&id, &next).unwrap();
                prop_assert!((terms.floor..=terms.ceiling).contains(&payday.amount));
                let largest = before.last_amount * i128::from(terms.max_step_bps) / 10_000;
                prop_assert!((payday.amount - before.last_amount).abs() <= largest);
            }
        }
    }

    #[test]
    fn the_amount_always_respects_the_limits(
        floor in 1i128..BASE,
        above in 0i128..BASE,
        more in 0i128..BASE,
        max_step_bps in 0u32..20_000,
        prices in prop::collection::vec(1i128..1_000_000_000_000_000, 1..40),
    ) {
        let mut terms = Setup::new().terms();
        terms.floor = floor;
        terms.base = floor + above;
        terms.ceiling = terms.base + more;
        terms.max_step_bps = max_step_bps;
        let mut last = terms.base;
        for price in &prices {
            let (amount, reason) = amount::follow(&terms, last, prices[0], *price).unwrap();
            let target = terms.base * price / prices[0];
            prop_assert!((terms.floor..=terms.ceiling).contains(&amount));
            prop_assert!((amount - last).abs() <= last * i128::from(max_step_bps) / 10_000);
            if reason == Reason::Followed {
                prop_assert_eq!(amount, target);
            }
            last = amount;
        }
    }
}
