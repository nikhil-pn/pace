//! These tests run against the real feed contract and a real Stellar asset
//! contract, not mocks.

use super::*;
use pace_feed::{Config, Feed, FeedClient as RealFeed, Item};
use soroban_sdk::{
    symbol_short,
    testutils::{Address as _, Events as _, Ledger as _},
    token::StellarAssetClient,
    vec, Event as _, Symbol, Vec,
};

const DAY: u64 = 86_400;
const MONTH: u64 = 30 * DAY;
const T0: u64 = 19_737 * DAY;
pub(crate) const GRACE: u64 = 7 * DAY;
pub(crate) const UNIT: i128 = 10_000_000; // 7 decimals
pub(crate) const BASE: i128 = 3_600 * UNIT;

pub(crate) struct Setup {
    pub(crate) env: Env,
    pub(crate) stipend: StipendClient<'static>,
    pub(crate) feed: RealFeed<'static>,
    pub(crate) token: TokenClient<'static>,
    pub(crate) mint: StellarAssetClient<'static>,
    pub(crate) reporters: Vec<Address>,
    pub(crate) funder: Address,
    pub(crate) people: Vec<Address>,
}

impl Setup {
    pub(crate) fn new() -> Self {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(T0);
        let many = |n: u32| {
            let mut list = Vec::new(&env);
            for _ in 0..n {
                list.push_back(Address::generate(&env));
            }
            list
        };
        let reporters = many(3);
        let people = many(2);
        let funder = Address::generate(&env);
        let config = Config {
            base: symbol_short!("UAH"),
            decimals: 2,
            resolution: DAY,
            items: vec![
                &env,
                Item {
                    symbol: symbol_short!("BREAD"),
                    qty_milli: 1_000,
                },
            ],
            reporters: reporters.clone(),
            quorum: 3,
            max_spread_bps: 2_000,
            max_age: DAY,
            window: 3_600,
        };
        let feed = RealFeed::new(&env, &env.register(Feed, (config,)));
        let stipend = StipendClient::new(&env, &env.register(Stipend, ()));
        let issuer = Address::generate(&env);
        let asset = env.register_stellar_asset_contract_v2(issuer).address();
        let mint = StellarAssetClient::new(&env, &asset);
        mint.mint(&funder, &(1_000_000 * UNIT));
        Setup {
            token: TokenClient::new(&env, &asset),
            env,
            stipend,
            feed,
            mint,
            reporters,
            funder,
            people,
        }
    }

    /// Four monthly paydays; between 100% and 150% of base; 10% a step.
    pub(crate) fn terms(&self) -> Terms {
        Terms {
            funder: self.funder.clone(),
            token: self.token.address.clone(),
            feed: self.feed.address.clone(),
            asset: Asset::Other(symbol_short!("BASKET")),
            paydays: vec![&self.env, day(0), day(1), day(2), day(3)],
            base: BASE,
            floor: BASE,
            ceiling: BASE * 3 / 2,
            start_price: 0,
            trigger_bps: 0,
            max_step_bps: 1_000,
            notice: 0,
            grace: GRACE,
            max_price_age: 0, // Pace's own feed answers for the exact payday
        }
    }

    /// One share for each of the two people.
    pub(crate) fn singles(&self) -> Vec<Person> {
        let mut list = Vec::new(&self.env);
        for address in self.people.iter() {
            list.push_back(Person { address, shares: 1 });
        }
        list
    }

    pub(crate) fn create(&self, deposit: i128) -> u32 {
        self.create_with(&self.terms(), deposit)
    }

    pub(crate) fn create_with(&self, terms: &Terms, deposit: i128) -> u32 {
        self.stipend.create(terms, &self.singles(), &deposit)
    }

    /// Moves to payday `n` and settles the feed there at this price.
    pub(crate) fn price(&self, n: u64, price: i128) {
        self.quotes(n, [price; 3]);
    }

    pub(crate) fn quotes(&self, n: u64, prices: [i128; 3]) {
        let t = day(n);
        self.env.ledger().set_timestamp(t);
        for (reporter, price) in self.reporters.iter().zip(prices) {
            self.feed.report(&reporter, &t, &t, &vec![&self.env, price]);
        }
        self.feed.settle(&t);
    }

    pub(crate) fn person(&self, i: u32) -> Address {
        self.people.get(i).unwrap()
    }
}

pub(crate) fn day(n: u64) -> u64 {
    T0 + n * MONTH
}

#[test]
fn payout_follows_the_price() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    s.price(0, 1_000);
    assert_eq!(s.stipend.open(&id).amount, BASE);
    s.price(1, 1_080);
    let second = s.stipend.open(&id);
    assert_eq!(second.amount, BASE * 108 / 100);
    assert_eq!(second.reason, Reason::Followed);
    assert_eq!(second.price, 1_080);

    assert_eq!(s.stipend.claim(&id, &1, &s.person(0)), BASE * 108 / 100);
    assert_eq!(s.token.balance(&s.person(0)), BASE * 108 / 100);
    assert_eq!(s.token.balance(&s.person(1)), 0);
}

#[test]
fn a_jump_is_spread_over_paydays_by_the_step_limit() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    s.price(0, 1_000);
    s.stipend.open(&id);
    s.price(1, 1_150);
    let first = s.stipend.open(&id);
    assert_eq!(
        (first.amount, first.reason),
        (BASE * 110 / 100, Reason::StepLimited)
    );
    s.price(2, 1_150);
    let second = s.stipend.open(&id);
    assert_eq!(
        (second.amount, second.reason),
        (BASE * 115 / 100, Reason::Followed)
    );
}

#[test]
fn never_pays_above_the_ceiling_or_below_the_floor() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.max_step_bps = 100_000;
    let id = s.create_with(&terms, BASE * 12);
    s.price(0, 1_000);
    s.stipend.open(&id);
    s.price(1, 9_000);
    let high = s.stipend.open(&id);
    assert_eq!((high.amount, high.reason), (BASE * 3 / 2, Reason::Ceiling));
    s.price(2, 10);
    let low = s.stipend.open(&id);
    assert_eq!((low.amount, low.reason), (BASE, Reason::Floor));
}

#[test]
fn a_refused_round_pays_the_last_amount_again_and_says_why() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    s.price(0, 1_000);
    s.stipend.open(&id);
    s.price(1, 1_050);
    s.stipend.open(&id);
    s.quotes(2, [1_100, 1_100, 2_000]);
    let payday = s.stipend.open(&id);
    assert_eq!(
        s.env.events().all().filter_by_contract(&s.stipend.address),
        [Opened {
            id,
            payday: 2,
            amount: BASE * 105 / 100,
            shares: 2,
            price: 0,
            reason: Reason::FeedRefused,
        }
        .to_xdr(&s.env, &s.stipend.address)]
    );
    assert_eq!(payday.amount, BASE * 105 / 100);
    assert_eq!(payday.reason, Reason::FeedRefused);
}

#[test]
fn a_refused_first_round_pays_base_and_the_index_starts_later() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    s.quotes(0, [1_000, 1_000, 2_000]);
    let first = s.stipend.open(&id);
    assert_eq!((first.amount, first.reason), (BASE, Reason::FeedRefused));
    s.price(1, 1_000);
    assert_eq!(s.stipend.open(&id).amount, BASE);
    assert_eq!(s.stipend.state(&id).unwrap().start_price, 1_000);
}

#[test]
fn an_undecided_round_cannot_be_used_to_freeze_the_amount() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    s.env.ledger().set_timestamp(day(0) + GRACE - 1);
    assert_eq!(s.stipend.try_open(&id), Err(Ok(Error::FeedPending)));
}

#[test]
fn a_dead_feed_delays_people_by_the_grace_time_but_never_starves_them() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    s.env.ledger().set_timestamp(day(0) + GRACE);
    let payday = s.stipend.open(&id);
    assert_eq!((payday.amount, payday.reason), (BASE, Reason::FeedSilent));
}

#[test]
fn grace_restarts_after_each_payday_when_catching_up() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    s.env.ledger().set_timestamp(day(3));
    assert_eq!(s.stipend.open(&id).reason, Reason::FeedSilent);
    assert_eq!(s.stipend.try_open(&id), Err(Ok(Error::FeedPending)));
}

#[test]
fn a_payday_cannot_open_early() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    s.price(0, 1_000);
    s.stipend.open(&id);
    assert_eq!(s.stipend.try_open(&id), Err(Ok(Error::TooEarly)));
}

#[test]
fn a_low_pot_pays_nobody_until_it_is_topped_up() {
    let s = Setup::new();
    let id = s.create(BASE * 2 - 1);
    s.price(0, 1_000);
    assert_eq!(s.stipend.try_open(&id), Err(Ok(Error::PotTooLow)));
    assert_eq!(s.stipend.state(&id).unwrap().opened, 0);
    let friend = Address::generate(&s.env);
    s.mint.mint(&friend, &1);
    s.stipend.fund(&id, &friend, &1);
    assert_eq!(s.stipend.open(&id).amount, BASE);
    assert_eq!(s.stipend.state(&id).unwrap().free, 0);
}

#[test]
fn nobody_is_paid_twice() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    s.price(0, 1_000);
    s.stipend.open(&id);
    s.stipend.claim(&id, &0, &s.person(0));
    assert!(s.stipend.is_paid(&id, &0, &s.person(0)));
    assert_eq!(
        s.stipend.try_claim(&id, &0, &s.person(0)),
        Err(Ok(Error::AlreadyPaid))
    );
    assert_eq!(s.token.balance(&s.person(0)), BASE);
}

#[test]
fn strangers_and_unopened_paydays_get_nothing() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    assert_eq!(
        s.stipend.try_claim(&id, &0, &s.person(0)),
        Err(Ok(Error::PaydayNotOpen))
    );
    s.price(0, 1_000);
    s.stipend.open(&id);
    let stranger = Address::generate(&s.env);
    assert_eq!(
        s.stipend.try_claim(&id, &0, &stranger),
        Err(Ok(Error::NotRecipient))
    );
    assert_eq!(
        s.stipend.try_claim(&9, &0, &s.person(0)),
        Err(Ok(Error::UnknownProgramme))
    );
}

#[test]
fn closing_returns_only_unpromised_money() {
    let s = Setup::new();
    let before = s.token.balance(&s.funder);
    let id = s.create(BASE * 12);
    s.price(0, 1_000);
    s.stipend.open(&id);
    assert_eq!(s.stipend.close(&id), BASE * 10);
    assert_eq!(s.token.balance(&s.funder), before - BASE * 2);
    // Money already promised is still there for both people.
    s.stipend.claim(&id, &0, &s.person(0));
    s.stipend.claim(&id, &0, &s.person(1));
    assert_eq!(s.token.balance(&s.stipend.address), 0);
    assert_eq!(s.stipend.try_open(&id), Err(Ok(Error::Finished)));
    assert_eq!(
        s.stipend.try_fund(&id, &s.funder, &1),
        Err(Ok(Error::Finished))
    );
    assert_eq!(s.stipend.close(&id), 0);
}

#[test]
fn only_the_funder_can_close() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    s.env.set_auths(&[]);
    assert!(s.stipend.try_close(&id).is_err());
    assert!(!s.stipend.state(&id).unwrap().closing);
}

#[test]
fn nobody_can_create_a_programme_with_someone_elses_money() {
    let s = Setup::new();
    s.env.set_auths(&[]);
    assert!(s
        .stipend
        .try_create(&s.terms(), &s.singles(), &BASE)
        .is_err());
    assert_eq!(s.stipend.count(), 0);
}

#[test]
fn programmes_do_not_share_money() {
    let s = Setup::new();
    let rich = s.create(BASE * 12);
    let poor = s.create(0);
    s.price(0, 1_000);
    assert_eq!(s.stipend.try_open(&poor), Err(Ok(Error::PotTooLow)));
    assert_eq!(s.stipend.close(&poor), 0);
    s.stipend.open(&rich);
    assert_eq!(s.token.balance(&s.stipend.address), BASE * 12);
}

#[test]
fn a_programme_ends_after_its_last_payday() {
    let s = Setup::new();
    let id = s.create(BASE * 12);
    assert_eq!(s.stipend.worst_case(&id), Some(BASE * 12));
    for n in 0..4 {
        s.price(n, 1_000);
        s.stipend.open(&id);
    }
    assert_eq!(s.stipend.try_open(&id), Err(Ok(Error::Finished)));
    assert_eq!(s.stipend.worst_case(&id), Some(0));
    assert_eq!(s.stipend.close(&id), BASE * 4);
}

#[test]
fn worst_case_deposit_is_enough_whatever_prices_do() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.max_step_bps = 1_000_000;
    let id = s.create_with(&terms, BASE * 12);
    for (n, price) in [1_i128, 1_000_000, 3, 999_999].into_iter().enumerate() {
        s.price(n as u64, price);
        s.stipend.open(&id);
        for person in s.people.iter() {
            s.stipend.claim(&id, &(n as u32), &person);
        }
    }
    let left = s.stipend.close(&id);
    assert!(left >= 0);
    assert_eq!(s.token.balance(&s.stipend.address), 0);
}

#[test]
fn bad_terms_are_rejected() {
    let s = Setup::new();
    let reject = |change: &dyn Fn(&mut Terms)| {
        let mut terms = s.terms();
        change(&mut terms);
        assert_eq!(
            s.stipend.try_create(&terms, &s.singles(), &0),
            Err(Ok(Error::BadTerms)),
            "{terms:?}"
        );
    };
    reject(&|t| t.paydays = Vec::new(&s.env));
    reject(&|t| t.paydays = vec![&s.env, day(1), day(0)]);
    reject(&|t| t.paydays = vec![&s.env, day(1), day(1)]);
    reject(&|t| t.floor = 0);
    reject(&|t| t.floor = t.base + 1);
    reject(&|t| t.ceiling = t.base - 1);
    reject(&|t| t.ceiling = i128::MAX);
    reject(&|t| t.start_price = -1);
    reject(&|t| t.notice = 5);
    assert_eq!(
        s.stipend.try_create(&s.terms(), &s.singles(), &-1),
        Err(Ok(Error::BadAmount))
    );
}

#[test]
fn rejects_empty_or_negative_top_ups() {
    let s = Setup::new();
    let id = s.create(0);
    for amount in [0, -5] {
        assert_eq!(
            s.stipend.try_fund(&id, &s.funder, &amount),
            Err(Ok(Error::BadAmount))
        );
    }
}

#[test]
fn a_single_item_can_be_followed_instead_of_the_basket() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.asset = Asset::Other(Symbol::new(&s.env, "BREAD"));
    let id = s.create_with(&terms, BASE * 12);
    s.price(0, 1_000);
    s.stipend.open(&id);
    s.price(1, 1_020);
    assert_eq!(s.stipend.open(&id).amount, BASE * 102 / 100);
}

#[test]
fn small_movements_change_nothing_until_they_add_up() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.trigger_bps = 500;
    let id = s.create_with(&terms, BASE * 12);
    s.price(0, 1_000);
    assert_eq!(s.stipend.open(&id).reason, Reason::Followed);
    s.price(1, 1_049);
    let quiet = s.stipend.open(&id);
    assert_eq!((quiet.amount, quiet.reason), (BASE, Reason::BelowTrigger));
    assert_eq!(quiet.price, 1_049);
    // 5% since the last change, although only 0.1% since the last payday.
    s.price(2, 1_050);
    let moved = s.stipend.open(&id);
    assert_eq!(
        (moved.amount, moved.reason),
        (BASE * 105 / 100, Reason::Followed)
    );
    // Downwards the same rule holds: 4.8% below the last amount.
    s.price(3, 1_000);
    assert_eq!(s.stipend.open(&id).reason, Reason::BelowTrigger);
}

#[test]
fn an_agreed_start_price_counts_from_the_first_payday() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.start_price = 1_000;
    let id = s.create_with(&terms, BASE * 12);
    s.price(0, 1_060);
    assert_eq!(s.stipend.open(&id).amount, BASE * 106 / 100);
    assert_eq!(s.stipend.state(&id).unwrap().start_price, 1_000);
}

#[test]
fn a_deposit_that_does_not_cover_the_notice_is_refused() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.notice = 2;
    let needed = terms.ceiling * 2 * 2;
    assert_eq!(
        s.stipend.try_create(&terms, &s.singles(), &(needed - 1)),
        Err(Ok(Error::PotTooLow))
    );
    let id = s.create_with(&terms, needed);
    assert_eq!(s.stipend.guaranteed(&id), Some(needed));
}

#[test]
fn ending_a_programme_one_second_before_payday_still_pays_the_notice() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.notice = 2;
    let id = s.create_with(&terms, BASE * 12);
    s.price(0, 1_000);
    s.stipend.open(&id);
    s.env.ledger().set_timestamp(day(1) - 1);
    // 10 of 12 base amounts are left; two paydays at 150% for two people stay.
    assert_eq!(s.stipend.close(&id), BASE * 4);
    assert_eq!(s.stipend.close(&id), 0);
    s.price(1, 1_100);
    assert_eq!(s.stipend.open(&id).amount, BASE * 110 / 100);
    s.price(2, 1_100);
    assert_eq!(s.stipend.open(&id).amount, BASE * 110 / 100);
    s.env.ledger().set_timestamp(day(3));
    assert_eq!(s.stipend.try_open(&id), Err(Ok(Error::Finished)));
    // What the notice paydays did not need goes back.
    assert_eq!(s.stipend.close(&id), BASE * 6 - BASE * 44 / 10);
    assert_eq!(
        s.token.balance(&s.stipend.address),
        BASE * 2 + BASE * 44 / 10
    );
}

#[test]
fn an_ending_programme_with_a_short_pot_shares_what_is_left() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.notice = 2;
    let id = s.create_with(&terms, BASE * 6);
    for n in 0..2 {
        s.price(n, 1_000);
        s.stipend.open(&id);
    }
    s.price(2, 1_100);
    s.stipend.close(&id); // 2 base amounts left, 2.2 needed
    let short = s.stipend.open(&id);
    assert_eq!((short.amount, short.reason), (BASE, Reason::PotShared));
    s.price(3, 1_100);
    let empty = s.stipend.open(&id);
    assert_eq!((empty.amount, empty.reason), (0, Reason::PotShared));
    assert_eq!(s.stipend.state(&id).unwrap().free, 0);
}

#[test]
fn the_largest_programme_fits_in_one_transaction() {
    let s = Setup::new();
    let mut terms = s.terms();
    let mut people = Vec::new(&s.env);
    for _ in 0..places::MAX_PEOPLE {
        let address = Address::generate(&s.env);
        people.push_back(Person { address, shares: 1 });
    }
    terms.paydays = Vec::new(&s.env);
    for n in 0..u64::from(MAX_PAYDAYS) {
        terms.paydays.push_back(day(n));
    }
    terms.notice = 1;
    // soroban-sdk enforces mainnet's per-transaction limits in tests.
    let id = s.stipend.create(&terms, &people, &(BASE * 260));
    for _ in people.len()..places::MAX_PLACES {
        s.stipend.set_shares(&id, &Address::generate(&s.env), &1);
    }
    assert_eq!(
        s.stipend
            .try_set_shares(&id, &Address::generate(&s.env), &1),
        Err(Ok(Error::TooManyPeople))
    );
    s.price(0, 1_000);
    assert_eq!(s.stipend.open(&id).shares, places::MAX_PLACES);
    let last = people.last().unwrap();
    assert_eq!(s.stipend.claim(&id, &0, &last.address), BASE);
    s.stipend.close(&id);
}
