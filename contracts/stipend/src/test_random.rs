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
    /// The funder changes someone's shares.
    Shares(u32, u32),
    Close,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => (1i128..5_000).prop_map(Step::Price),
        1 => Just(Step::Refuse),
        1 => Just(Step::Silence),
        5 => (0u32..4, 0u32..2).prop_map(|(payday, who)| Step::Claim(payday, who)),
        1 => (1i128..5_000).prop_map(|whole| Step::Fund(whole * UNIT)),
        2 => (0u32..2, 0u32..4).prop_map(|(who, shares)| Step::Shares(who, shares)),
        1 => Just(Step::Close),
    ]
}

/// Money the contract still owes for opened paydays.
fn owed(s: &Setup, id: u32) -> i128 {
    let places = s.stipend.places(&id).unwrap();
    (0..4)
        .filter_map(|n| s.stipend.payday(&id, &n).map(|payday| (n, payday)))
        .map(|(n, payday)| {
            let unpaid = s
                .people
                .iter()
                .filter(|person| !s.stipend.is_paid(&id, &n, person));
            let shares = |person| i128::from(places::shares_of(&places, &person, n));
            payday.amount * unpaid.map(shares).sum::<i128>()
        })
        .sum()
}

/// Shares of both people on the next `notice` paydays: what they can count on.
fn outlook(s: &Setup, id: u32, notice: u32) -> std::vec::Vec<(u32, u32, u32)> {
    let state = s.stipend.state(&id).unwrap();
    let places = s.stipend.places(&id).unwrap();
    (state.opened..state.end.min(state.opened + notice))
        .flat_map(|n| [(n, 0), (n, 1)])
        .map(|(n, i)| (n, i, places::shares_of(&places, &s.person(i), n)))
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 96, ..ProptestConfig::default() })]

    #[test]
    fn money_is_never_lost_or_made(
        deposit in 0i128..120_000,
        notice in 0u32..3,
        trigger_bps in 0u32..1_500,
        steps in prop::collection::vec(step(), 1..24),
    ) {
        let s = Setup::new();
        let mut terms = s.terms();
        terms.notice = notice;
        terms.trigger_bps = trigger_bps;
        let total = s.token.balance(&s.funder);
        let needed = terms.ceiling * 2 * i128::from(notice);
        let created = s.stipend.try_create(&terms, &s.singles(), &(deposit * UNIT));
        prop_assert_eq!(created.is_ok(), deposit * UNIT >= needed);
        let Ok(id) = created else { return Ok(()) };
        let id = id.unwrap();
        for step in steps {
            let next = s.stipend.state(&id).unwrap().opened;
            let n = u64::from(next);
            let before = s.stipend.state(&id).unwrap();
            let promised = outlook(&s, id, notice);
            let safe = s.stipend.guaranteed(&id).unwrap();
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
                Step::Shares(who, shares) => {
                    let _ = s.stipend.try_set_shares(&id, &s.person(who), &shares);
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

            // Nobody loses shares on a payday they could already count on, and
            // the money that was safe is still there or was set aside for them.
            let places = s.stipend.places(&id).unwrap();
            for (n, i, shares) in promised {
                prop_assert!(places::shares_of(&places, &s.person(i), n) >= shares);
                prop_assert!(n < state.end);
            }
            if state.opened == next {
                prop_assert!(state.free >= safe);
            }

            if state.opened > next {
                let payday = s.stipend.payday(&id, &next).unwrap();
                if payday.reason == Reason::PotShared {
                    prop_assert!(state.closing);
                    continue;
                }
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
        trigger_bps in 0u32..5_000,
        prices in prop::collection::vec(1i128..1_000_000_000_000_000, 1..40),
    ) {
        let mut terms = Setup::new().terms();
        terms.floor = floor;
        terms.base = floor + above;
        terms.ceiling = terms.base + more;
        terms.max_step_bps = max_step_bps;
        terms.trigger_bps = trigger_bps;
        let mut last = terms.base;
        for price in &prices {
            let (amount, reason) = amount::follow(&terms, last, prices[0], *price).unwrap();
            let target = terms.base * price / prices[0];
            prop_assert!((terms.floor..=terms.ceiling).contains(&amount));
            prop_assert!((amount - last).abs() <= last * i128::from(max_step_bps) / 10_000);
            match reason {
                Reason::Followed => prop_assert_eq!(amount, target),
                Reason::BelowTrigger => {
                    prop_assert_eq!(amount, last);
                    let gap = (target - last).abs() * 10_000;
                    prop_assert!(gap < last * i128::from(trigger_bps));
                }
                _ => prop_assert!(amount != target),
            }
            last = amount;
        }
    }
}
