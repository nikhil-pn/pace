use super::*;
use soroban_sdk::{
    testutils::{
        storage::Persistent as _, Address as _, Events as _, Ledger as _, MockAuth, MockAuthInvoke,
    },
    vec, Event as _, IntoVal,
};

const DAY: u64 = 86_400;
const T1: u64 = 19_737 * DAY; // 15 January 2024
const T2: u64 = T1 + 31 * DAY;
const HOUR: u64 = 3_600;

struct Setup {
    env: Env,
    feed: FeedClient<'static>,
    reporters: [Address; 3],
}

impl Setup {
    /// Three reporters, two goods: 2 kg of BREAD and half a kilo of RICE.
    fn new() -> Self {
        Self::with(|_| {})
    }

    fn with(change: impl FnOnce(&mut Config)) -> Self {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(T1 + HOUR);
        let reporters = [(); 3].map(|_| Address::generate(&env));
        let mut config = config(&env, &reporters);
        change(&mut config);
        let id = env.register(Feed, (config,));
        let feed = FeedClient::new(&env, &id);
        Setup {
            env,
            feed,
            reporters,
        }
    }

    fn report(&self, who: usize, timestamp: u64, bread: i128, rice: i128) {
        self.feed.report(
            &self.reporters[who],
            &timestamp,
            &timestamp,
            &vec![&self.env, bread, rice],
        );
    }

    fn full_round(&self, timestamp: u64, bread: [i128; 3], rice: [i128; 3]) -> Round {
        for i in 0..3 {
            self.report(i, timestamp, bread[i], rice[i]);
        }
        self.feed.settle(&timestamp)
    }

    fn asset(&self, name: &str) -> Asset {
        Asset::Other(Symbol::new(&self.env, name))
    }
}

fn config(env: &Env, reporters: &[Address; 3]) -> Config {
    Config {
        base: symbol_short!("UAH"),
        decimals: 2,
        resolution: DAY,
        items: vec![
            env,
            Item {
                symbol: symbol_short!("BREAD"),
                qty_milli: 2_000,
            },
            Item {
                symbol: symbol_short!("RICE"),
                qty_milli: 500,
            },
        ],
        reporters: Vec::from_slice(env, reporters),
        quorum: 3,
        max_spread_bps: 2_000,
        max_age: 2 * DAY,
        window: HOUR,
    }
}

#[test]
fn takes_the_median_of_each_item_and_prices_the_basket() {
    let s = Setup::new();
    let round = s.full_round(T1, [4_300, 4_100, 4_200], [5_000, 5_400, 5_100]);
    assert_eq!(round.items.get(0).unwrap().median, 4_200);
    assert_eq!(round.items.get(1).unwrap().median, 5_100);
    assert_eq!(round.basket, 2 * 4_200 + 5_100 / 2);
    assert_eq!(
        s.feed.price(&s.asset("BASKET"), &T1),
        Some(PriceData {
            price: 10_950,
            timestamp: T1
        })
    );
}

#[test]
fn a_lying_reporter_cannot_pull_the_median_outside_the_honest_range() {
    let s = Setup::with(|c| c.max_spread_bps = 100_000);
    let round = s.full_round(T1, [4_200, 4_300, 9_000], [5_000, 5_000, 5_000]);
    assert_eq!(round.items.get(0).unwrap().median, 4_300);
}

#[test]
fn refuses_an_item_when_sources_are_too_far_apart_and_says_so() {
    let s = Setup::new();
    for i in 0..3 {
        s.report(i, T1, [4_000, 4_000, 4_801][i], 5_000);
    }
    let round = s.feed.settle(&T1);
    assert_eq!(
        s.env.events().all(),
        [Refused {
            timestamp: T1,
            item: symbol_short!("BREAD"),
            verdict: Verdict::Spread,
            spread_bps: 2_003,
        }
        .to_xdr(&s.env, &s.feed.address)]
    );
    assert_eq!(round.items.get(0).unwrap().verdict, Verdict::Spread);
    assert_eq!(round.basket, 0);
    assert_eq!(s.feed.price(&s.asset("BASKET"), &T1), None);
    assert_eq!(s.feed.price(&s.asset("BREAD"), &T1), None);
    // The other good was fine and stays readable.
    assert_eq!(s.feed.price(&s.asset("RICE"), &T1).unwrap().price, 5_000);
    assert!(s.feed.settled(&T1));
}

#[test]
fn accepts_a_spread_exactly_at_the_limit() {
    let s = Setup::new();
    let round = s.full_round(T1, [4_000, 4_000, 4_800], [5_000; 3]);
    assert_eq!(round.items.get(0).unwrap().spread_bps, 2_000);
    assert_eq!(round.items.get(0).unwrap().verdict, Verdict::Accepted);
}

#[test]
fn refuses_when_a_source_has_no_price() {
    let s = Setup::new();
    let round = s.full_round(T1, [4_000, 0, 4_100], [5_000; 3]);
    assert_eq!(round.items.get(0).unwrap().verdict, Verdict::Missing);
    assert_eq!(round.basket, 0);
}

#[test]
fn refuses_when_a_source_repeats_an_old_price() {
    let s = Setup::new();
    s.report(0, T1, 4_000, 5_000);
    s.report(1, T1, 4_000, 5_000);
    let old = T1 - 2 * DAY - 1;
    s.feed
        .report(&s.reporters[2], &T1, &old, &vec![&s.env, 4_000, 5_000]);
    let round = s.feed.settle(&T1);
    assert_eq!(round.items.get(0).unwrap().verdict, Verdict::Stale);
    assert_eq!(round.basket, 0);
}

#[test]
fn an_observation_exactly_max_age_old_is_still_fresh() {
    let s = Setup::new();
    s.report(0, T1, 4_000, 5_000);
    s.report(1, T1, 4_000, 5_000);
    let limit = T1 - 2 * DAY;
    s.feed
        .report(&s.reporters[2], &T1, &limit, &vec![&s.env, 4_000, 5_000]);
    assert!(s.feed.settle(&T1).basket > 0);
}

#[test]
fn quorum_of_two_works_and_averages_the_middle_pair() {
    let s = Setup::with(|c| c.quorum = 2);
    let round = s.full_round(T1, [4_000, 0, 4_101], [5_000; 3]);
    assert_eq!(round.items.get(0).unwrap().median, 4_050);
}

#[test]
fn an_incomplete_round_waits_for_the_window_then_settles_as_refused() {
    let s = Setup::new();
    s.report(0, T1, 4_000, 5_000);
    s.report(1, T1, 4_000, 5_000);
    assert_eq!(s.feed.try_settle(&T1), Err(Ok(Error::WindowOpen)));
    s.env.ledger().set_timestamp(T1 + 2 * HOUR);
    let round = s.feed.settle(&T1);
    assert_eq!(round.items.get(0).unwrap().verdict, Verdict::Missing);
}

#[test]
fn a_round_nobody_reported_cannot_be_settled() {
    let s = Setup::new();
    assert_eq!(s.feed.try_settle(&T1), Err(Ok(Error::NothingReported)));
    assert!(!s.feed.settled(&T1));
}

#[test]
fn a_settled_round_is_final() {
    let s = Setup::new();
    s.full_round(T1, [4_000; 3], [5_000; 3]);
    assert_eq!(s.feed.try_settle(&T1), Err(Ok(Error::RoundClosed)));
    let late = s
        .feed
        .try_report(&s.reporters[0], &T1, &T1, &vec![&s.env, 1, 1]);
    assert_eq!(late, Err(Ok(Error::RoundClosed)));
    let older = T1 - DAY;
    let backdated = s
        .feed
        .try_report(&s.reporters[0], &older, &older, &vec![&s.env, 1, 1]);
    assert_eq!(backdated, Err(Ok(Error::RoundClosed)));
}

#[test]
fn a_reporter_cannot_change_an_answer() {
    let s = Setup::new();
    s.report(0, T1, 4_000, 5_000);
    let again = s
        .feed
        .try_report(&s.reporters[0], &T1, &T1, &vec![&s.env, 9_000, 9_000]);
    assert_eq!(again, Err(Ok(Error::AlreadyReported)));
}

#[test]
fn strangers_cannot_report() {
    let s = Setup::new();
    let stranger = Address::generate(&s.env);
    let result = s
        .feed
        .try_report(&stranger, &T1, &T1, &vec![&s.env, 4_000, 5_000]);
    assert_eq!(result, Err(Ok(Error::NotReporter)));
}

#[test]
fn a_reporter_must_sign_for_itself() {
    let s = Setup::new();
    let prices = vec![&s.env, 4_000_i128, 5_000];
    // Reporter 0 signs, but the call claims to be reporter 1.
    let result = s
        .feed
        .mock_auths(&[MockAuth {
            address: &s.reporters[0],
            invoke: &MockAuthInvoke {
                contract: &s.feed.address,
                fn_name: "report",
                args: (&s.reporters[1], T1, T1, &prices).into_val(&s.env),
                sub_invokes: &[],
            },
        }])
        .try_report(&s.reporters[1], &T1, &T1, &prices);
    assert!(result.is_err());
    assert_eq!(s.feed.report_of(&T1, &s.reporters[1]), None);
}

#[test]
fn rejects_malformed_reports() {
    let s = Setup::new();
    let r = &s.reporters[0];
    let good = vec![&s.env, 4_000, 5_000];
    let one = vec![&s.env, 4_000];
    let negative = vec![&s.env, -1, 5_000];
    let huge = vec![&s.env, MAX_PRICE + 1, 5_000];
    let report = |ts: u64, seen: u64, p: &Vec<i128>| s.feed.try_report(r, &ts, &seen, p);
    assert_eq!(report(T1 + 1, T1, &good), Err(Ok(Error::BadTimestamp)));
    assert_eq!(report(0, 0, &good), Err(Ok(Error::BadTimestamp)));
    assert_eq!(report(T1, T1, &one), Err(Ok(Error::WrongItemCount)));
    assert_eq!(report(T1, T1, &negative), Err(Ok(Error::PriceOutOfRange)));
    assert_eq!(report(T1, T1, &huge), Err(Ok(Error::PriceOutOfRange)));
    let tomorrow = T1 + DAY;
    assert_eq!(report(tomorrow, T1, &good), Err(Ok(Error::FromTheFuture)));
    assert_eq!(report(T1, tomorrow, &good), Err(Ok(Error::FromTheFuture)));
}

#[test]
fn an_observation_from_after_the_round_is_rejected() {
    let s = Setup::new();
    s.env.ledger().set_timestamp(T2);
    let next_day = T1 + DAY;
    let result = s
        .feed
        .try_report(&s.reporters[0], &T1, &next_day, &vec![&s.env, 4_000, 5_000]);
    assert_eq!(result, Err(Ok(Error::FromTheFuture)));
}

#[test]
fn the_largest_prices_and_basket_do_not_overflow() {
    let s = Setup::with(|c| {
        let env = c.items.env().clone();
        c.items = Vec::new(&env);
        for name in [
            "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P",
        ] {
            c.items.push_back(Item {
                symbol: Symbol::new(&env, name),
                qty_milli: u32::MAX,
            });
        }
    });
    let mut prices = Vec::new(&s.env);
    for _ in 0..16 {
        prices.push_back(MAX_PRICE);
    }
    for r in &s.reporters {
        s.feed.report(r, &T1, &T1, &prices);
    }
    assert!(s.feed.settle(&T1).basket > MAX_PRICE);
}

#[test]
fn one_absurd_report_refuses_the_round_but_does_not_jam_it() {
    let s = Setup::new();
    let round = s.full_round(T1, [1, 1, MAX_PRICE], [5_000; 3]);
    assert_eq!(round.items.get(0).unwrap().verdict, Verdict::Spread);
    assert_eq!(round.items.get(0).unwrap().spread_bps, u32::MAX);
}

#[test]
fn sep40_reads_skip_refused_rounds_and_come_newest_first() {
    let s = Setup::new();
    s.env.ledger().set_timestamp(T2 + 31 * DAY);
    let t3 = T2 + 29 * DAY;
    s.full_round(T1, [4_000; 3], [5_000; 3]);
    s.full_round(T2, [4_000, 4_000, 8_000], [5_200; 3]);
    s.full_round(t3, [4_400; 3], [5_400; 3]);

    let bread = s.asset("BREAD");
    let prices = s.feed.prices(&bread, &5).unwrap();
    assert_eq!(prices.len(), 2);
    assert_eq!(prices.get(0).unwrap().timestamp, t3);
    assert_eq!(prices.get(1).unwrap().timestamp, T1);
    assert_eq!(s.feed.prices(&s.asset("RICE"), &5).unwrap().len(), 3);
    assert_eq!(s.feed.prices(&s.asset("RICE"), &2).unwrap().len(), 2);
    assert_eq!(s.feed.prices(&bread, &0), None);
    assert_eq!(s.feed.lastprice(&bread).unwrap().price, 4_400);
    assert_eq!(s.feed.latest(), t3);
}

#[test]
fn sep40_metadata() {
    let s = Setup::new();
    assert_eq!(s.feed.base(), s.asset("UAH"));
    assert_eq!(s.feed.decimals(), 2);
    assert_eq!(s.feed.resolution(), 86_400);
    assert_eq!(
        s.feed.assets(),
        vec![&s.env, s.asset("BASKET"), s.asset("BREAD"), s.asset("RICE")]
    );
}

#[test]
fn price_accepts_any_time_inside_the_round_and_nothing_unknown() {
    let s = Setup::new();
    s.full_round(T1, [4_000; 3], [5_000; 3]);
    let bread = s.asset("BREAD");
    assert_eq!(s.feed.price(&bread, &(T1 + DAY - 1)).unwrap().timestamp, T1);
    assert_eq!(s.feed.price(&bread, &(T1 + DAY)), None);
    assert_eq!(s.feed.price(&s.asset("GOLD"), &T1), None);
    let stellar_asset = Asset::Stellar(Address::generate(&s.env));
    assert_eq!(s.feed.price(&stellar_asset, &T1), None);
}

#[test]
fn an_empty_feed_answers_none() {
    let s = Setup::new();
    assert_eq!(s.feed.lastprice(&s.asset("BASKET")), None);
    assert_eq!(s.feed.prices(&s.asset("BASKET"), &5), None);
    assert_eq!(s.feed.latest(), 0);
}

#[test]
fn bad_configurations_cannot_be_deployed() {
    let env = Env::default();
    let reporters = [(); 3].map(|_| Address::generate(&env));
    let good = config(&env, &reporters);
    let mut bad: std::vec::Vec<Config> = std::vec::Vec::new();
    let mut add = |change: &dyn Fn(&mut Config)| {
        let mut c = good.clone();
        change(&mut c);
        bad.push(c);
    };
    add(&|c| c.quorum = 1);
    add(&|c| c.quorum = 4);
    add(&|c| c.resolution = 0);
    add(&|c| c.max_spread_bps = 0);
    add(&|c| c.items = Vec::new(&env));
    add(&|c| c.items.push_back(c.items.get(0).unwrap()));
    add(&|c| c.reporters.set(2, reporters[0].clone()));
    add(&|c| {
        c.items.push_back(Item {
            symbol: BASKET,
            qty_milli: 1,
        })
    });
    add(&|c| {
        c.items.push_back(Item {
            symbol: symbol_short!("FREE"),
            qty_milli: 0,
        })
    });
    for c in bad {
        assert!(!valid(&c));
    }
    assert!(valid(&good));
}

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn the_constructor_enforces_the_configuration() {
    Setup::with(|c| c.quorum = 0);
}

#[test]
fn prices_seen_this_second_count_and_later_ones_do_not() {
    let s = Setup::new();
    s.env.ledger().set_timestamp(T1);
    let prices = vec![&s.env, 4_000, 5_000];
    let report = |who: usize, seen: u64| s.feed.try_report(&s.reporters[who], &T1, &seen, &prices);
    assert_eq!(report(0, T1), Ok(Ok(())));
    assert_eq!(report(1, T1 + 1), Err(Ok(Error::FromTheFuture)));
}

#[test]
fn reports_and_rounds_can_be_read_back() {
    let s = Setup::new();
    let who = &s.reporters[1];
    assert_eq!(s.feed.report_of(&T1, who), None);
    assert_eq!(s.feed.round(&T1), None);
    let round = s.full_round(T1, [4_000; 3], [5_000; 3]);
    assert_eq!(s.feed.round(&T1), Some(round));
    let report = s.feed.report_of(&T1, who).unwrap();
    assert_eq!(report.prices, vec![&s.env, 4_000, 5_000]);
    assert_eq!(report.observed_at, T1);
}

#[test]
fn a_verdict_is_kept_for_at_least_ninety_days() {
    let s = Setup::new();
    s.full_round(T1, [4_000; 3], [5_000; 3]);
    let ttl = s.env.as_contract(&s.feed.address, || {
        s.env.storage().persistent().get_ttl(&Key::Round(T1))
    });
    assert_eq!(ttl, 90 * 24 * 60 * 60 / 5);
}
