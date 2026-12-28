//! Pace stipend: recurring payouts that follow a price index.
//!
//! A funder locks money for a list of people and a list of paydays. On each
//! payday everyone gets `base * price now / price at the start` per share, inside
//! limits the funder fixed in advance. Small price movements change nothing. When
//! the feed refuses a round, the last amount is paid again and the payday records
//! why.
//!
//! Opening a payday sets the money for everyone aside first. Claims are then
//! independent, so one recipient who cannot receive never blocks the others.
//!
//! A funder who ends a programme, or cuts someone's shares, still owes the notice
//! paydays agreed at the start, and cannot take that money back.
#![no_std]

#[cfg(test)]
extern crate std;

mod amount;
mod places;
mod types;

#[cfg(test)]
mod test;
#[cfg(test)]
mod test_any_oracle;
#[cfg(test)]
mod test_people;
#[cfg(test)]
mod test_random;

use soroban_sdk::{
    contract, contractclient, contractevent, contractimpl, token::TokenClient, Address, Env,
    IntoVal, TryFromVal, Val, Vec,
};

use types::Key;
pub use types::{Asset, Error, Payday, Person, Place, PriceData, Reason, State, Terms};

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
    pub shares: u32,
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

/// Someone's shares change from payday `from` on. 0 shares means they leave.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SharesSet {
    #[topic]
    pub id: u32,
    #[topic]
    pub recipient: Address,
    pub shares: u32,
    pub from: u32,
}

/// The programme stops after `end` paydays.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Closed {
    #[topic]
    pub id: u32,
    pub end: u32,
    pub refund: i128,
}

#[contract]
pub struct Stipend;

#[contractimpl]
impl Stipend {
    /// Creates a programme, takes the first deposit and returns its id. The
    /// deposit must cover the notice paydays, even at the ceiling.
    pub fn create(
        env: Env,
        terms: Terms,
        people: Vec<Person>,
        deposit: i128,
    ) -> Result<u32, Error> {
        terms.funder.require_auth();
        if !valid(&terms) {
            return Err(Error::BadTerms);
        }
        let places =
            places::start(&env, &people, &env.current_contract_address()).ok_or(Error::BadTerms)?;
        let end = terms.paydays.len();
        // If the whole programme can be calculated, so can every part of it.
        cost(&terms, &places, 0, end).ok_or(Error::BadTerms)?;
        if deposit < 0 {
            return Err(Error::BadAmount);
        }
        if deposit < cost(&terms, &places, 0, terms.notice).ok_or(Error::BadTerms)? {
            return Err(Error::PotTooLow);
        }
        let id: u32 = env.storage().instance().get(&Key::Count).unwrap_or(0);
        env.storage().instance().set(&Key::Count, &(id + 1));
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_TARGET);
        save(&env, &Key::Terms(id), &terms);
        save(&env, &Key::Places(id), &places);
        save(
            &env,
            &Key::State(id),
            &State {
                opened: 0,
                end,
                free: deposit,
                start_price: terms.start_price,
                last_amount: terms.base,
                last_opened_at: env.ledger().timestamp(),
                closing: false,
            },
        );
        if deposit > 0 {
            pull(&env, &terms.token, &terms.funder, deposit)?;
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
        let terms: Terms = load(&env, &Key::Terms(id))?;
        let mut state = load_running(&env, id)?;
        state.free = state.free.checked_add(amount).ok_or(Error::BadAmount)?;
        save(&env, &Key::State(id), &state);
        pull(&env, &terms.token, &from, amount)?;
        Funded { id, from, amount }.publish(&env);
        Ok(())
    }

    /// Lets someone join, leave (0 shares) or change shares, and returns the first
    /// payday this counts for. More shares count from the next payday, but only if
    /// the pot still covers the notice paydays of everyone. Fewer shares count
    /// after the notice.
    pub fn set_shares(env: Env, id: u32, recipient: Address, shares: u32) -> Result<u32, Error> {
        let terms: Terms = load(&env, &Key::Terms(id))?;
        terms.funder.require_auth();
        let state = load_running(&env, id)?;
        if state.closing {
            return Err(Error::Closing);
        }
        if shares > places::MAX_SHARES || recipient == env.current_contract_address() {
            return Err(Error::BadTerms);
        }
        let key = Key::Places(id);
        let mut places: Vec<Place> = load(&env, &key)?;
        let from = places::change(
            &env,
            &mut places,
            recipient.clone(),
            shares,
            state.opened,
            terms.notice,
        )?;
        cost(&terms, &places, state.opened, state.end).ok_or(Error::BadAmount)?;
        let grows = shares > 0 && from == state.opened;
        if grows && state.free < promised(&terms, &places, &state).ok_or(Error::BadAmount)? {
            return Err(Error::PotTooLow);
        }
        save(&env, &key, &places);
        SharesSet {
            id,
            recipient,
            shares,
            from,
        }
        .publish(&env);
        Ok(from)
    }

    /// Opens the next payday: fixes the amount and sets the money aside for
    /// every recipient. Anyone may call it.
    pub fn open(env: Env, id: u32) -> Result<Payday, Error> {
        let terms: Terms = load(&env, &Key::Terms(id))?;
        let places: Vec<Place> = load(&env, &Key::Places(id))?;
        let mut state = load_running(&env, id)?;
        let index = state.opened;
        let timestamp = terms.paydays.get(index).ok_or(Error::Finished)?;
        let now = env.ledger().timestamp();
        if now < timestamp {
            return Err(Error::TooEarly);
        }

        let Decision {
            mut amount,
            mut reason,
            price,
        } = decide(&env, &terms, &mut state, timestamp, now)?;
        state.last_amount = amount;

        let shares = places::sum(&places, index, index + 1);
        let mut total = amount.checked_mul(shares).ok_or(Error::BadAmount)?;
        if state.free < total {
            if !state.closing {
                return Err(Error::PotTooLow);
            }
            // Nobody will top up a programme that is ending. Share what is left.
            amount = state.free / shares;
            total = amount * shares;
            reason = Reason::PotShared;
        }
        state.free -= total;
        state.opened += 1;
        state.last_opened_at = now;
        let payday = Payday {
            timestamp,
            amount,
            shares: shares as u32, // at most MAX_PLACES * MAX_SHARES
            price,
            reason,
        };
        save(&env, &Key::State(id), &state);
        save(&env, &Key::Payday(id, index), &payday);
        Opened {
            id,
            payday: index,
            amount,
            shares: payday.shares,
            price,
            reason,
        }
        .publish(&env);
        Ok(payday)
    }

    /// Pays one recipient for one opened payday. Anyone may call it; the money
    /// only ever goes to the recipient. Works after the programme is closed.
    pub fn claim(env: Env, id: u32, payday: u32, recipient: Address) -> Result<i128, Error> {
        let terms: Terms = load(&env, &Key::Terms(id))?;
        let places: Vec<Place> = load(&env, &Key::Places(id))?;
        let opened = Self::payday(env.clone(), id, payday).ok_or(Error::PaydayNotOpen)?;
        let shares = places::shares_of(&places, &recipient, payday);
        if shares == 0 {
            return Err(Error::NotRecipient);
        }
        let key = Key::Paid(id, payday, recipient.clone());
        if env.storage().persistent().has(&key) {
            return Err(Error::AlreadyPaid);
        }
        save(&env, &key, &true);
        let amount = opened.amount * i128::from(shares);
        TokenClient::new(&env, &terms.token).transfer(
            &env.current_contract_address(),
            &recipient,
            &amount,
        );
        Paid {
            id,
            recipient,
            payday,
            amount,
        }
        .publish(&env);
        Ok(amount)
    }

    /// Ends a programme after its notice paydays and returns the money that not
    /// even the ceiling can need until then. Call it again after the last payday
    /// to collect the rest. Paydays that are already open stay payable.
    pub fn close(env: Env, id: u32) -> Result<i128, Error> {
        let terms: Terms = load(&env, &Key::Terms(id))?;
        terms.funder.require_auth();
        let places: Vec<Place> = load(&env, &Key::Places(id))?;
        let mut state: State = load(&env, &Key::State(id))?;
        state.end = state.end.min(state.opened + terms.notice);
        state.closing = true;
        let kept = promised(&terms, &places, &state).ok_or(Error::BadAmount)?;
        let refund = (state.free - kept).max(0);
        state.free -= refund;
        save(&env, &Key::State(id), &state);
        if refund > 0 {
            TokenClient::new(&env, &terms.token).transfer(
                &env.current_contract_address(),
                &terms.funder,
                &refund,
            );
        }
        Closed {
            id,
            end: state.end,
            refund,
        }
        .publish(&env);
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

    /// Everyone's shares, past and future changes included.
    pub fn places(env: Env, id: u32) -> Option<Vec<Place>> {
        env.storage().persistent().get(&Key::Places(id))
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
        let state = Self::state(env.clone(), id)?;
        cost(
            &Self::terms(env.clone(), id)?,
            &Self::places(env, id)?,
            state.opened,
            state.end,
        )
    }

    /// The part of the pot the funder cannot take back by ending the programme
    /// now: the notice paydays at the ceiling, or the whole pot if it holds less.
    pub fn guaranteed(env: Env, id: u32) -> Option<i128> {
        let state = Self::state(env.clone(), id)?;
        let terms = Self::terms(env.clone(), id)?;
        Some(promised(&terms, &Self::places(env, id)?, &state)?.min(state.free))
    }
}

/// What a payday pays per share, why, and the price used (0 for none).
struct Decision {
    amount: i128,
    reason: Reason,
    price: i128,
}

fn decide(
    env: &Env,
    terms: &Terms,
    state: &mut State,
    timestamp: u64,
    now: u64,
) -> Result<Decision, Error> {
    let feed = FeedClient::new(env, &terms.feed);
    if let Some(price) = usable_price(&feed, terms, timestamp) {
        let start = if state.start_price == 0 {
            price
        } else {
            state.start_price
        };
        // A price too large to calculate with counts as no price.
        if let Some((amount, reason)) = amount::follow(terms, state.last_amount, start, price) {
            state.start_price = start;
            return Ok(Decision {
                amount,
                reason,
                price,
            });
        }
    }
    let patience = timestamp
        .max(state.last_opened_at)
        .saturating_add(terms.grace);
    let reason = if matches!(feed.try_settled(&timestamp), Ok(Ok(true))) {
        Reason::FeedRefused
    } else if now >= patience {
        Reason::FeedSilent
    } else {
        return Err(Error::FeedPending);
    };
    Ok(Decision {
        amount: state.last_amount,
        reason,
        price: 0,
    })
}

/// Cost of the paydays `from..until` if every one of them reaches the ceiling.
fn cost(terms: &Terms, places: &Vec<Place>, from: u32, until: u32) -> Option<i128> {
    terms.ceiling.checked_mul(places::sum(places, from, until))
}

/// Cost of the paydays that ending the programme now would leave.
fn promised(terms: &Terms, places: &Vec<Place>, state: &State) -> Option<i128> {
    let until = state.end.min(state.opened + terms.notice);
    cost(terms, places, state.opened, until)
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
    (1..=MAX_PAYDAYS).contains(&terms.paydays.len())
        && terms.floor > 0
        && terms.floor <= terms.base
        && terms.base <= terms.ceiling
        && terms.start_price >= 0
        && terms.notice <= terms.paydays.len()
        && ascending
}

/// Takes exactly `amount`. A token that delivers less, for example because it
/// charges a fee, would leave the pots of other programmes to pay for it.
fn pull(env: &Env, token: &Address, from: &Address, amount: i128) -> Result<(), Error> {
    let token = TokenClient::new(env, token);
    let pot = env.current_contract_address();
    let before = token.balance(&pot);
    token.transfer(from, &pot, &amount);
    if token.balance(&pot).checked_sub(before) != Some(amount) {
        return Err(Error::BadAmount);
    }
    Ok(())
}

fn load<V: TryFromVal<Env, Val>>(env: &Env, key: &Key) -> Result<V, Error> {
    let storage = env.storage().persistent();
    let value = storage.get(key).ok_or(Error::UnknownProgramme)?;
    storage.extend_ttl(key, TTL_THRESHOLD, TTL_TARGET);
    Ok(value)
}

/// State of a programme that still has paydays to open.
fn load_running(env: &Env, id: u32) -> Result<State, Error> {
    let state: State = load(env, &Key::State(id))?;
    if state.opened >= state.end {
        return Err(Error::Finished);
    }
    Ok(state)
}

fn save<V: IntoVal<Env, Val>>(env: &Env, key: &Key, value: &V) {
    let storage = env.storage().persistent();
    storage.set(key, value);
    storage.extend_ttl(key, TTL_THRESHOLD, TTL_TARGET);
}
