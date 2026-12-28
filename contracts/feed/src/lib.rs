//! Pace feed: what a basket of everyday goods costs, as a contract can read it.
//!
//! A fixed set of reporters post prices for a round. Anyone may then settle the
//! round. Each item gets the median of its fresh prices, or is refused when
//! prices are missing, stale or too far apart. The basket has a cost only if
//! every item was accepted. Reads follow SEP-40, so a consumer written for
//! another SEP-40 oracle can read this one.
#![no_std]

#[cfg(test)]
extern crate std;

mod math;
mod types;

#[cfg(test)]
mod test;

use soroban_sdk::{
    contract, contractevent, contractimpl, panic_with_error, symbol_short, Address, Env, Symbol,
    Vec,
};

use types::Key;
pub use types::{Asset, Config, Error, Item, ItemResult, PriceData, Report, Round, Verdict};

/// Upper bound on a price. It keeps every sum far from overflow, so one absurd
/// report can never make a round impossible to settle.
pub const MAX_PRICE: i128 = 1_000_000_000_000_000_000_000_000;
const MAX_ITEMS: u32 = 16;
const MAX_REPORTERS: u32 = 9;
/// Most records `prices` returns, and most rounds it looks through.
const MAX_RECORDS: u32 = 20;
const MAX_SCAN: u32 = 40;

/// Ledgers close about every 5 seconds: 17,280 a day.
const TTL_TARGET: u32 = 90 * 17_280;
const TTL_THRESHOLD: u32 = 60 * 17_280;

/// Name under which the whole basket is priced.
const BASKET: Symbol = symbol_short!("BASKET");

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reported {
    #[topic]
    pub timestamp: u64,
    #[topic]
    pub reporter: Address,
    pub observed_at: u64,
    pub prices: Vec<i128>,
}

/// Every item was accepted and the basket has a price.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Priced {
    #[topic]
    pub timestamp: u64,
    pub basket: i128,
}

/// The basket got no price. Names the first item that failed and why.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refused {
    #[topic]
    pub timestamp: u64,
    pub item: Symbol,
    pub verdict: Verdict,
    pub spread_bps: u32,
}

#[contract]
pub struct Feed;

#[contractimpl]
impl Feed {
    pub fn __constructor(env: Env, config: Config) {
        if !valid(&config) {
            panic_with_error!(&env, Error::BadConfig);
        }
        env.storage().instance().set(&Key::Config, &config);
    }

    /// Posts one reporter's prices for a round, in the order of `config().items`.
    /// Use 0 for an item without a price. Each reporter answers once per round.
    pub fn report(
        env: Env,
        reporter: Address,
        timestamp: u64,
        observed_at: u64,
        prices: Vec<i128>,
    ) -> Result<(), Error> {
        reporter.require_auth();
        let config = load_config(&env);
        if !config.reporters.contains(&reporter) {
            return Err(Error::NotReporter);
        }
        if timestamp == 0 || !timestamp.is_multiple_of(config.resolution) {
            return Err(Error::BadTimestamp);
        }
        let now = env.ledger().timestamp();
        if observed_at > now || timestamp > now || observed_at >= timestamp + config.resolution {
            return Err(Error::FromTheFuture);
        }
        if timestamp <= latest(&env) {
            return Err(Error::RoundClosed);
        }
        if prices.len() != config.items.len() {
            return Err(Error::WrongItemCount);
        }
        if prices.iter().any(|p| !(0..=MAX_PRICE).contains(&p)) {
            return Err(Error::PriceOutOfRange);
        }
        let key = Key::Report(timestamp, reporter.clone());
        if env.storage().persistent().has(&key) {
            return Err(Error::AlreadyReported);
        }
        save(
            &env,
            &key,
            &Report {
                observed_at,
                prices: prices.clone(),
            },
        );
        let opened = Key::Opened(timestamp);
        if !env.storage().persistent().has(&opened) {
            save(&env, &opened, &now);
        }
        Reported {
            timestamp,
            reporter,
            observed_at,
            prices,
        }
        .publish(&env);
        Ok(())
    }

    /// Closes a round and stores its result for good. Anyone may call it, once
    /// all reporters have answered or the reporting window has passed.
    pub fn settle(env: Env, timestamp: u64) -> Result<Round, Error> {
        let config = load_config(&env);
        let previous = latest(&env);
        if timestamp <= previous {
            return Err(Error::RoundClosed);
        }
        let opened: u64 = env
            .storage()
            .persistent()
            .get(&Key::Opened(timestamp))
            .ok_or(Error::NothingReported)?;

        let mut reports: Vec<Report> = Vec::new(&env);
        for reporter in config.reporters.iter() {
            if let Some(report) = load_report(&env, timestamp, reporter) {
                reports.push_back(report);
            }
        }
        let now = env.ledger().timestamp();
        if reports.len() < config.reporters.len() && now < opened + config.window {
            return Err(Error::WindowOpen);
        }

        let round = compute(&env, &config, &reports, timestamp, previous, now);
        save(&env, &Key::Round(timestamp), &round);
        env.storage().instance().set(&Key::Latest, &timestamp);
        announce(&env, &config, &round);
        Ok(round)
    }

    // SEP-40 reads

    pub fn base(env: Env) -> Asset {
        Asset::Other(load_config(&env).base)
    }

    pub fn assets(env: Env) -> Vec<Asset> {
        let mut assets = Vec::from_array(&env, [Asset::Other(BASKET)]);
        for item in load_config(&env).items.iter() {
            assets.push_back(Asset::Other(item.symbol));
        }
        assets
    }

    pub fn decimals(env: Env) -> u32 {
        load_config(&env).decimals
    }

    pub fn resolution(env: Env) -> u32 {
        load_config(&env).resolution as u32
    }

    /// Accepted price for the round that contains `timestamp`. `None` when that
    /// round is not settled, or was refused.
    pub fn price(env: Env, asset: Asset, timestamp: u64) -> Option<PriceData> {
        let config = load_config(&env);
        let start = timestamp - timestamp % config.resolution;
        price_in(&config, &asset, &load_round(&env, start)?)
    }

    /// Newest accepted prices first. Returns at most 20 and looks through at
    /// most 40 rounds.
    pub fn prices(env: Env, asset: Asset, records: u32) -> Option<Vec<PriceData>> {
        let config = load_config(&env);
        let mut found = Vec::new(&env);
        let mut cursor = latest(&env);
        for _ in 0..MAX_SCAN {
            if cursor == 0 || found.len() >= records.min(MAX_RECORDS) {
                break;
            }
            let Some(round) = load_round(&env, cursor) else {
                break;
            };
            if let Some(price) = price_in(&config, &asset, &round) {
                found.push_back(price);
            }
            cursor = round.previous;
        }
        (!found.is_empty()).then_some(found)
    }

    /// Newest accepted price. Check its timestamp: refused rounds are skipped.
    pub fn lastprice(env: Env, asset: Asset) -> Option<PriceData> {
        Self::prices(env, asset, 1)?.first()
    }

    // Reads beyond SEP-40

    /// True once a round has a verdict. Together with an empty `price` it means
    /// "refused", as opposed to "not decided yet".
    pub fn settled(env: Env, timestamp: u64) -> bool {
        env.storage().persistent().has(&Key::Round(timestamp))
    }

    pub fn round(env: Env, timestamp: u64) -> Option<Round> {
        load_round(&env, timestamp)
    }

    pub fn report_of(env: Env, timestamp: u64, reporter: Address) -> Option<Report> {
        load_report(&env, timestamp, reporter)
    }

    /// Timestamp of the newest settled round, 0 before the first.
    pub fn latest(env: Env) -> u64 {
        latest(&env)
    }

    pub fn config(env: Env) -> Config {
        load_config(&env)
    }
}

fn valid(config: &Config) -> bool {
    let reporters = config.reporters.len();
    let unique_reporters = config
        .reporters
        .iter()
        .enumerate()
        .all(|(i, r)| config.reporters.first_index_of(&r) == Some(i as u32));
    let unique_items = config.items.iter().enumerate().all(|(i, item)| {
        item.qty_milli > 0
            && item.symbol != BASKET
            && config
                .items
                .iter()
                .take(i)
                .all(|other| other.symbol != item.symbol)
    });
    (1..=MAX_ITEMS).contains(&config.items.len())
        && (2..=MAX_REPORTERS).contains(&reporters)
        && (2..=reporters).contains(&config.quorum)
        && (1..=u64::from(u32::MAX)).contains(&config.resolution)
        && config.max_spread_bps > 0
        && config.window <= u64::from(u32::MAX)
        && unique_reporters
        && unique_items
}

/// Turns the reports of one round into its result.
fn compute(
    env: &Env,
    config: &Config,
    reports: &Vec<Report>,
    timestamp: u64,
    previous: u64,
    settled_at: u64,
) -> Round {
    let oldest = timestamp.saturating_sub(config.max_age);
    let mut items = Vec::new(env);
    let mut cost_milli: i128 = 0;
    let mut complete = true;
    for (i, item) in config.items.iter().enumerate() {
        let mut fresh = Vec::new(env);
        let mut answered = 0;
        for report in reports.iter() {
            let price = report.prices.get_unchecked(i as u32);
            if price > 0 {
                answered += 1;
                if report.observed_at >= oldest {
                    math::insert_sorted(&mut fresh, price);
                }
            }
        }
        let result = math::judge(&fresh, answered, config.quorum, config.max_spread_bps);
        complete &= result.verdict == Verdict::Accepted;
        cost_milli += result.median * i128::from(item.qty_milli);
        items.push_back(result);
    }
    Round {
        timestamp,
        items,
        // 0 is reserved for "refused", so a complete basket costs at least 1.
        basket: if complete {
            (cost_milli / 1_000).max(1)
        } else {
            0
        },
        previous,
        settled_at,
    }
}

fn announce(env: &Env, config: &Config, round: &Round) {
    let failed = round
        .items
        .iter()
        .zip(config.items.iter())
        .find(|(result, _)| result.verdict != Verdict::Accepted);
    match failed {
        None => Priced {
            timestamp: round.timestamp,
            basket: round.basket,
        }
        .publish(env),
        Some((result, item)) => Refused {
            timestamp: round.timestamp,
            item: item.symbol,
            verdict: result.verdict,
            spread_bps: result.spread_bps,
        }
        .publish(env),
    }
}

/// Reads one asset out of a settled round, if it was accepted there.
fn price_in(config: &Config, asset: &Asset, round: &Round) -> Option<PriceData> {
    let Asset::Other(symbol) = asset else {
        return None;
    };
    let price = if *symbol == BASKET {
        round.basket
    } else {
        let at = config.items.iter().position(|i| i.symbol == *symbol)?;
        round.items.get(at as u32)?.median
    };
    (price > 0).then_some(PriceData {
        price,
        timestamp: round.timestamp,
    })
}

fn load_config(env: &Env) -> Config {
    let storage = env.storage().instance();
    storage.extend_ttl(TTL_THRESHOLD, TTL_TARGET);
    storage.get(&Key::Config).unwrap()
}

fn latest(env: &Env) -> u64 {
    env.storage().instance().get(&Key::Latest).unwrap_or(0)
}

fn load_round(env: &Env, timestamp: u64) -> Option<Round> {
    env.storage().persistent().get(&Key::Round(timestamp))
}

fn load_report(env: &Env, timestamp: u64, reporter: Address) -> Option<Report> {
    env.storage()
        .persistent()
        .get(&Key::Report(timestamp, reporter))
}

fn save<V: soroban_sdk::IntoVal<Env, soroban_sdk::Val>>(env: &Env, key: &Key, value: &V) {
    let storage = env.storage().persistent();
    storage.set(key, value);
    storage.extend_ttl(key, TTL_THRESHOLD, TTL_TARGET);
}
