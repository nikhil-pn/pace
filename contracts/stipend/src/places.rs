//! Who is paid on which payday, and how many shares they get. Pure arithmetic.
//!
//! A place is one person's shares over a range of paydays. Changing someone's
//! shares ends their place and starts another, so paydays that were already
//! opened keep the shares they were opened with.

use soroban_sdk::{Address, Env, Vec};

use crate::types::{Error, Person, Place};

/// Most places in one programme, past ones included.
pub const MAX_PLACES: u32 = 150;
/// Most people at the start.
pub const MAX_PEOPLE: u32 = 100;
pub const MAX_SHARES: u32 = 10_000;
/// End of a place that has no end yet.
const OPEN_END: u32 = u32::MAX;

/// Places of the people a programme starts with, or `None` if the list is empty,
/// too long, or names someone twice.
pub fn start(env: &Env, people: &Vec<Person>, forbidden: &Address) -> Option<Vec<Place>> {
    if !(1..=MAX_PEOPLE).contains(&people.len()) {
        return None;
    }
    let mut seen = Vec::new(env);
    let mut places = Vec::new(env);
    for Person { address, shares } in people.iter() {
        if !(1..=MAX_SHARES).contains(&shares) || address == *forbidden || seen.contains(&address) {
            return None;
        }
        seen.push_back(address.clone());
        places.push_back(Place {
            address,
            shares,
            from: 0,
            until: OPEN_END,
        });
    }
    Some(places)
}

/// Shares one person has on a payday. 0 when they have no place.
pub fn shares_of(places: &Vec<Place>, address: &Address, payday: u32) -> u32 {
    places
        .iter()
        .find(|p| p.address == *address && p.from <= payday && payday < p.until)
        .map_or(0, |p| p.shares)
}

/// Shares of everyone, added up over the paydays `from..until`.
pub fn sum(places: &Vec<Place>, from: u32, until: u32) -> i128 {
    places
        .iter()
        .map(|p| {
            let paydays = p.until.min(until).saturating_sub(p.from.max(from));
            i128::from(p.shares) * i128::from(paydays)
        })
        .sum()
}

/// Gives `address` this many shares from the first payday it is allowed to start
/// on, and returns that payday. More shares start at `next`. Fewer shares, or
/// none, start `notice` paydays later, so nobody loses a payday they could
/// already count on.
pub fn change(
    env: &Env,
    places: &mut Vec<Place>,
    address: Address,
    shares: u32,
    next: u32,
    notice: u32,
) -> Result<u32, Error> {
    let promised = places
        .iter()
        .filter(|p| p.address == address && p.until > next)
        .map(|p| p.shares)
        .max()
        .unwrap_or(0);
    if promised == 0 && shares == 0 {
        return Err(Error::NotRecipient);
    }
    let from = if shares >= promised {
        next
    } else {
        next + notice
    };
    let mut changed = Vec::new(env);
    for mut place in places.iter() {
        if place.address == address {
            place.until = place.until.min(from);
        }
        if place.from < place.until {
            changed.push_back(place);
        }
    }
    if shares > 0 {
        changed.push_back(Place {
            address,
            shares,
            from,
            until: OPEN_END,
        });
    }
    if changed.len() > MAX_PLACES {
        return Err(Error::TooManyPeople);
    }
    *places = changed;
    Ok(from)
}
