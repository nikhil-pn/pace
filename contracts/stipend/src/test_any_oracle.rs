//! The stipend must work with a standard SEP-40 oracle that knows nothing about
//! Pace, and must keep paying when an oracle misbehaves.

use super::test::{day, Setup, BASE, GRACE};
use super::*;
use soroban_sdk::{contracttype, symbol_short, testutils::Ledger as _, Symbol};

/// How the oracle below behaves.
#[contracttype]
#[derive(Clone)]
enum Mood {
    /// Answers with this price, seen this many seconds before the time asked for.
    Quotes(i128, u64),
    /// Answers with a price from after the time asked for.
    FromTheFuture,
    Empty,
    Crashes,
}

/// A plain oracle: `price` as in SEP-40 and, like Reflector, no `settled`.
#[contract]
struct PlainOracle;

const MOOD: Symbol = symbol_short!("MOOD");

#[contractimpl]
impl PlainOracle {
    pub fn set(env: Env, mood: Mood) {
        env.storage().instance().set(&MOOD, &mood);
    }

    pub fn price(env: Env, _asset: Asset, timestamp: u64) -> Option<PriceData> {
        let (price, timestamp) = match env.storage().instance().get(&MOOD).unwrap() {
            Mood::Quotes(price, age) => (price, timestamp - age),
            Mood::FromTheFuture => (100, timestamp + 1),
            Mood::Empty => return None,
            Mood::Crashes => panic!("oracle crashed"),
        };
        Some(PriceData { price, timestamp })
    }
}

const MAX_AGE: u64 = 600;

struct Plain {
    s: Setup,
    oracle: PlainOracleClient<'static>,
    id: u32,
}

impl Plain {
    fn new() -> Self {
        let s = Setup::new();
        let oracle = PlainOracleClient::new(&s.env, &s.env.register(PlainOracle, ()));
        let mut terms = s.terms();
        terms.feed = oracle.address.clone();
        terms.asset = Asset::Other(symbol_short!("EUR"));
        terms.max_price_age = MAX_AGE;
        let id = s.create_with(&terms, BASE * 12);
        Plain { s, oracle, id }
    }

    /// Opens payday `n`, `wait` seconds after its date.
    fn open(&self, n: u64, wait: u64, mood: Mood) -> Result<Payday, Error> {
        self.oracle.set(&mood);
        self.s.env.ledger().set_timestamp(day(n) + wait);
        match self.s.stipend.try_open(&self.id) {
            Ok(payday) => Ok(payday.unwrap()),
            Err(error) => Err(error.unwrap()),
        }
    }
}

#[test]
fn follows_an_oracle_that_only_speaks_sep_40() {
    let p = Plain::new();
    let first = p.open(0, 0, Mood::Quotes(106_826_073_459_200, 0)).unwrap();
    assert_eq!((first.amount, first.reason), (BASE, Reason::Followed));
    let second = p.open(1, 0, Mood::Quotes(112_167_377_132_160, 0)).unwrap();
    assert_eq!(second.amount, BASE * 105 / 100);
    assert_eq!(second.reason, Reason::Followed);
}

#[test]
fn accepts_a_price_up_to_the_age_limit_and_not_one_second_older() {
    let p = Plain::new();
    assert!(p.open(0, 0, Mood::Quotes(100, MAX_AGE)).is_ok());
    let late = p.open(1, 0, Mood::Quotes(110, MAX_AGE + 1));
    assert_eq!(late, Err(Error::FeedPending));
}

#[test]
fn never_uses_a_price_from_after_the_payday() {
    let p = Plain::new();
    assert_eq!(p.open(0, 0, Mood::FromTheFuture), Err(Error::FeedPending));
}

#[test]
fn zero_and_negative_prices_do_not_count() {
    let p = Plain::new();
    for price in [0, -1, i128::MIN] {
        let answer = p.open(0, 0, Mood::Quotes(price, 0));
        assert_eq!(answer, Err(Error::FeedPending));
    }
}

#[test]
fn a_missing_or_crashing_oracle_delays_people_but_never_locks_their_money() {
    let p = Plain::new();
    p.open(0, 0, Mood::Quotes(100, 0)).unwrap();
    for (n, mood) in [(1, Mood::Empty), (2, Mood::Crashes)] {
        assert_eq!(p.open(n, GRACE - 1, mood.clone()), Err(Error::FeedPending));
        let payday = p.open(n, GRACE, mood).unwrap();
        assert_eq!((payday.amount, payday.reason), (BASE, Reason::FeedSilent));
    }
}

#[test]
fn an_absurd_price_counts_as_no_price_and_cannot_block_a_payday() {
    let p = Plain::new();
    p.open(0, 0, Mood::Quotes(1, 0)).unwrap();
    let before = p.s.stipend.state(&p.id);
    let absurd = Mood::Quotes(i128::MAX, 0);
    assert_eq!(p.open(1, 0, absurd.clone()), Err(Error::FeedPending));
    assert_eq!(p.s.stipend.state(&p.id), before);
    let payday = p.open(1, GRACE, absurd).unwrap();
    assert_eq!((payday.amount, payday.price), (BASE, 0));
    assert_eq!(payday.reason, Reason::FeedSilent);
    assert_eq!(p.s.stipend.state(&p.id).unwrap().start_price, 1);
}

#[test]
fn an_absurd_first_price_does_not_become_the_start() {
    let p = Plain::new();
    p.open(0, GRACE, Mood::Quotes(i128::MAX, 0)).unwrap();
    assert_eq!(p.s.stipend.state(&p.id).unwrap().start_price, 0);
}

#[test]
fn a_price_that_falls_to_zero_does_not_cut_the_amount() {
    let p = Plain::new();
    p.open(0, 0, Mood::Quotes(1_000, 0)).unwrap();
    assert_eq!(p.open(1, 0, Mood::Quotes(0, 0)), Err(Error::FeedPending));
}
