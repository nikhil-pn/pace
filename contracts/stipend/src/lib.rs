//! Pace stipend: recurring payouts that follow a price index.
//!
//! A funder locks money for a list of people and a list of paydays. On each
//! payday everyone gets `base * price now / price at the start`, inside limits
//! the funder fixed in advance. When the feed refuses a round, the last amount
//! is paid again and the payday records why.
//!
//! Opening a payday sets the money for everyone aside first. Claims are then
//! independent, so one recipient who cannot receive never blocks the others.
#![no_std]

#[cfg(test)]
extern crate std;

mod amount;
mod types;

#[cfg(test)]
mod test;
#[cfg(test)]
mod test_any_oracle;
#[cfg(test)]
mod test_random;

use soroban_sdk::{
    contract, contractclient, contractevent, contractimpl, token::TokenClient, Address, Env,
    IntoVal, Val,
};

use types::Key;
pub use types::{Asset, Error, Payday, PriceData, Reason, State, Terms};

const MAX_RECIPIENTS: u32 = 100;
const MAX_PAYDAYS: u32 = 120;

/// Ledgers close about every 5 seconds: 17,280 a day.
const TTL_TARGET: u32 = 90 * 17_280;
const TTL_THRESHOLD: u32 = 60 * 17_280;

/// What a feed is asked. `price` is SEP-40 and enough on its own, so any standard
/// oracle works. `settled` is optional: a feed that has it can say "refused"
/// straight away, and one that lacks it is given the grace time instead.
#[contractclient(name = "FeedClient")]
pub trait PriceFeed {
    fn price(env: Env, asset: Asset, timestamp: u64) -> Option<PriceData>;
    fn settled(env: Env, timestamp: u64) -> bool;
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Created {
    #[topic]
    pub id: u32,
    #[topic]
    pub funder: Address,
    pub deposit: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Funded {
    #[topic]
    pub id: u32,
    pub from: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Opened {
    #[topic]
    pub id: u32,
    #[topic]
    pub payday: u32,
    pub amount: i128,
    pub price: i128,
    pub reason: Reason,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Paid {
    #[topic]
    pub id: u32,
    #[topic]
    pub recipient: Address,
    pub payday: u32,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Closed {
    #[topic]
    pub id: u32,
    pub refund: i128,
}

#[contract]
pub struct Stipend;

#[contractimpl]
impl Stipend {
    /// Creates a programme, takes the first deposit and returns its id.
    pub fn create(env: Env, terms: Terms, deposit: i128) -> Result<u32, Error> {
        terms.funder.require_auth();
        if !valid(&terms) {
            return Err(Error::BadTerms);
        }
        if deposit < 0 {
            return Err(Error::BadAmount);
        }
        let id: u32 = env.storage().instance().get(&Key::Count).unwrap_or(0);
        env.storage().instance().set(&Key::Count, &(id + 1));
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_TARGET);
        save(&env, &Key::Terms(id), &terms);
        save(
            &env,
            &Key::State(id),
            &State {
                opened: 0,
                free: deposit,
                start_price: 0,
                last_amount: terms.base,
                last_opened_at: env.ledger().timestamp(),
                closed: false,
            },
        );
        if deposit > 0 {
            pull(&env, &terms.token, &terms.funder, deposit);
        }
        Created {
            id,
            funder: terms.funder,
            deposit,
        }
        .publish(&env);
        Ok(id)
    }

    /// Adds money to a programme. Anyone may.
    pub fn fund(env: Env, id: u32, from: Address, amount: i128) -> Result<(), Error> {
        from.require_auth();
        if amount <= 0 {
            return Err(Error::BadAmount);
        }
        let terms = load_terms(&env, id)?;
        let mut state = load_open_state(&env, id)?;
        state.free = state.free.checked_add(amount).ok_or(Error::BadAmount)?;
        save(&env, &Key::State(id), &state);
        pull(&env, &terms.token, &from, amount);
        Funded { id, from, amount }.publish(&env);
        Ok(())
    }

    /// Opens the next payday: fixes the amount and sets the money aside for
    /// every recipient. Anyone may call it.
    pub fn open(env: Env, id: u32) -> Result<Payday, Error> {
        let terms = load_terms(&env, id)?;
        let mut state = load_open_state(&env, id)?;
        let index = state.opened;
        let timestamp = terms.paydays.get(index).ok_or(Error::Finished)?;
        let now = env.ledger().timestamp();
        if now < timestamp {
            return Err(Error::TooEarly);
        }

        let feed = FeedClient::new(&env, &terms.feed);
        let price = usable_price(&feed, &terms, timestamp);
        let (amount, reason) = match price {
            Some(price) => {
                if state.start_price == 0 {
                    state.start_price = price;
                }
                amount::follow(&terms, state.last_amount, state.start_price, price)
                    .ok_or(Error::BadAmount)?
            }
            None if matches!(feed.try_settled(&timestamp), Ok(Ok(true))) => {
                (state.last_amount, Reason::FeedRefused)
            }
            None if now
                >= timestamp
                    .max(state.last_opened_at)
                    .saturating_add(terms.grace) =>
            {
                (state.last_amount, Reason::FeedSilent)
            }
            None => return Err(Error::FeedPending),
        };

        let total = amount
            .checked_mul(i128::from(terms.recipients.len()))
            .ok_or(Error::BadAmount)?;
        if state.free < total {
            return Err(Error::PotTooLow);
        }
        state.free -= total;
        state.opened += 1;
        state.last_amount = amount;
        state.last_opened_at = now;
        let payday = Payday {
            timestamp,
            amount,
            price: price.unwrap_or(0),
            reason,
        };
        save(&env, &Key::State(id), &state);
        save(&env, &Key::Payday(id, index), &payday);
        Opened {
            id,
            payday: index,
            amount,
            price: payday.price,
            reason,
        }
        .publish(&env);
        Ok(payday)
    }

    /// Pays one recipient for one opened payday. Anyone may call it; the money
    /// only ever goes to the recipient. Works after the programme is closed.
    pub fn claim(env: Env, id: u32, payday: u32, recipient: Address) -> Result<i128, Error> {
        let terms = load_terms(&env, id)?;
        if !terms.recipients.contains(&recipient) {
            return Err(Error::NotRecipient);
        }
        let opened = Self::payday(env.clone(), id, payday).ok_or(Error::PaydayNotOpen)?;
        let key = Key::Paid(id, payday, recipient.clone());
        if env.storage().persistent().has(&key) {
            return Err(Error::AlreadyPaid);
        }
        save(&env, &key, &true);
        TokenClient::new(&env, &terms.token).transfer(
            &env.current_contract_address(),
            &recipient,
            &opened.amount,
        );
        Paid {
            id,
            recipient,
            payday,
            amount: opened.amount,
        }
        .publish(&env);
        Ok(opened.amount)
    }

    /// Ends a programme and returns the money not yet promised. Paydays that
    /// are already open stay payable.
    pub fn close(env: Env, id: u32) -> Result<i128, Error> {
        let terms = load_terms(&env, id)?;
        terms.funder.require_auth();
        let mut state = load_open_state(&env, id)?;
        let refund = state.free;
        state.free = 0;
        state.closed = true;
        save(&env, &Key::State(id), &state);
        if refund > 0 {
            TokenClient::new(&env, &terms.token).transfer(
                &env.current_contract_address(),
                &terms.funder,
                &refund,
            );
        }
        Closed { id, refund }.publish(&env);
        Ok(refund)
    }

    pub fn count(env: Env) -> u32 {
        env.storage().instance().get(&Key::Count).unwrap_or(0)
    }

    pub fn terms(env: Env, id: u32) -> Option<Terms> {
        env.storage().persistent().get(&Key::Terms(id))
    }

    pub fn state(env: Env, id: u32) -> Option<State> {
        env.storage().persistent().get(&Key::State(id))
    }

    pub fn payday(env: Env, id: u32, payday: u32) -> Option<Payday> {
        env.storage().persistent().get(&Key::Payday(id, payday))
    }

    pub fn is_paid(env: Env, id: u32, payday: u32, recipient: Address) -> bool {
        env.storage()
            .persistent()
            .has(&Key::Paid(id, payday, recipient))
    }

    /// The most a programme can still cost, if every remaining payday reaches
    /// the ceiling. A funder who deposits this can never run short.
    pub fn worst_case(env: Env, id: u32) -> Option<i128> {
        let terms: Terms = Self::terms(env.clone(), id)?;
        let left = terms.paydays.len() - Self::state(env, id)?.opened;
        terms
            .ceiling
            .checked_mul(i128::from(terms.recipients.len()))?
            .checked_mul(i128::from(left))
    }
}

/// The feed's price for a payday, or `None` if it has none, fails, or answers with
/// a price from the wrong time. A failing feed must not lock people's money.
///
/// The payday's own date is asked for, never "the latest", so whoever opens the
/// payday cannot wait for a price they like. They cannot fake a failure either:
/// the host does not let a contract catch a missing footprint or budget.
fn usable_price(feed: &FeedClient, terms: &Terms, timestamp: u64) -> Option<i128> {
    let Ok(Ok(Some(data))) = feed.try_price(&terms.asset, &timestamp) else {
        return None;
    };
    let age = timestamp.checked_sub(data.timestamp)?;
    (data.price > 0 && age <= terms.max_price_age).then_some(data.price)
}

fn valid(terms: &Terms) -> bool {
    let ascending = terms
        .paydays
        .iter()
        .zip(terms.paydays.iter().skip(1))
        .all(|(a, b)| a < b);
    let unique = terms
        .recipients
        .iter()
        .enumerate()
        .all(|(i, r)| terms.recipients.first_index_of(&r) == Some(i as u32));
    (1..=MAX_PAYDAYS).contains(&terms.paydays.len())
        && (1..=MAX_RECIPIENTS).contains(&terms.recipients.len())
        && terms.floor > 0
        && terms.floor <= terms.base
        && terms.base <= terms.ceiling
        && ascending
        && unique
}

fn pull(env: &Env, token: &Address, from: &Address, amount: i128) {
    TokenClient::new(env, token).transfer(from, env.current_contract_address(), &amount);
}

fn load_terms(env: &Env, id: u32) -> Result<Terms, Error> {
    let key = Key::Terms(id);
    let storage = env.storage().persistent();
    let terms = storage.get(&key).ok_or(Error::UnknownProgramme)?;
    storage.extend_ttl(&key, TTL_THRESHOLD, TTL_TARGET);
    Ok(terms)
}

fn load_open_state(env: &Env, id: u32) -> Result<State, Error> {
    let state: State = env
        .storage()
        .persistent()
        .get(&Key::State(id))
        .ok_or(Error::UnknownProgramme)?;
    if state.closed {
        return Err(Error::Closed);
    }
    Ok(state)
}

fn save<V: IntoVal<Env, Val>>(env: &Env, key: &Key, value: &V) {
    let storage = env.storage().persistent();
    storage.set(key, value);
    storage.extend_ttl(key, TTL_THRESHOLD, TTL_TARGET);
}
