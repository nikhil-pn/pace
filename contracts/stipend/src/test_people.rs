//! People join, leave and have households of different sizes.

use super::test::{Setup, BASE, UNIT};
use super::*;
use soroban_sdk::{
    testutils::{storage::Persistent as _, Address as _, Ledger as _},
    vec,
};

/// Two people with 1 and 3 shares, two paydays of notice, and a pot that is
/// enough for everything.
fn households(s: &Setup) -> u32 {
    let mut terms = s.terms();
    terms.notice = 2;
    let people = vec![
        &s.env,
        Person {
            address: s.person(0),
            shares: 1,
        },
        Person {
            address: s.person(1),
            shares: 3,
        },
    ];
    s.stipend.create(&terms, &people, &(BASE * 100))
}

/// Opens payday `n` at an unchanged price and returns what each person can claim.
fn payday(s: &Setup, id: u32, n: u32, people: &[&Address]) -> std::vec::Vec<i128> {
    s.price(u64::from(n), 1_000);
    s.stipend.open(&id);
    let claim = |who: &&Address| match s.stipend.try_claim(&id, &n, who) {
        Ok(amount) => amount.unwrap() / BASE,
        Err(error) => {
            assert_eq!(error, Ok(Error::NotRecipient));
            0
        }
    };
    people.iter().map(claim).collect()
}

#[test]
fn a_household_is_paid_per_share() {
    let s = Setup::new();
    let id = households(&s);
    let (a, b) = (s.person(0), s.person(1));
    assert_eq!(payday(&s, id, 0, &[&a, &b]), [1, 3]);
    assert_eq!(s.token.balance(&b), BASE * 3);
    assert_eq!(s.stipend.payday(&id, &0).unwrap().shares, 4);
    assert!(s.stipend.is_paid(&id, &0, &a));
    assert!(!s.stipend.is_paid(&id, &1, &a));
    assert_eq!(s.stipend.count(), 1);
}

#[test]
fn someone_new_is_paid_from_the_next_payday_and_not_for_past_ones() {
    let s = Setup::new();
    let id = households(&s);
    let (a, new) = (s.person(0), Address::generate(&s.env));
    payday(&s, id, 0, &[&a]);
    assert_eq!(s.stipend.set_shares(&id, &new, &2), 1);
    assert_eq!(
        s.stipend.try_claim(&id, &0, &new),
        Err(Ok(Error::NotRecipient))
    );
    assert_eq!(payday(&s, id, 1, &[&a, &new]), [1, 2]);
}

#[test]
fn someone_who_leaves_is_still_paid_during_the_notice() {
    let s = Setup::new();
    let id = households(&s);
    let (a, b) = (s.person(0), s.person(1));
    payday(&s, id, 0, &[]);
    assert_eq!(s.stipend.set_shares(&id, &b, &0), 3);
    assert_eq!(payday(&s, id, 1, &[&a, &b]), [1, 3]);
    assert_eq!(payday(&s, id, 2, &[&a, &b]), [1, 3]);
    assert_eq!(payday(&s, id, 3, &[&a, &b]), [1, 0]);
    // The payday opened before the change is still theirs.
    assert_eq!(s.stipend.claim(&id, &0, &b), BASE * 3);
}

#[test]
fn a_smaller_household_changes_after_the_notice_and_a_bigger_one_at_once() {
    let s = Setup::new();
    let id = households(&s);
    let (a, b) = (s.person(0), s.person(1));
    assert_eq!(s.stipend.set_shares(&id, &a, &2), 0);
    assert_eq!(s.stipend.set_shares(&id, &b, &1), 2);
    assert_eq!(payday(&s, id, 0, &[&a, &b]), [2, 3]);
    assert_eq!(payday(&s, id, 1, &[&a, &b]), [2, 3]);
    assert_eq!(payday(&s, id, 2, &[&a, &b]), [2, 1]);
}

#[test]
fn a_second_cut_cannot_shorten_the_notice_of_the_first() {
    let s = Setup::new();
    let id = households(&s);
    let b = s.person(1);
    assert_eq!(s.stipend.set_shares(&id, &b, &2), 2);
    payday(&s, id, 0, &[]);
    // 3 shares are promised for payday 1, so 0 shares can start at 3 only.
    assert_eq!(s.stipend.set_shares(&id, &b, &0), 3);
    assert_eq!(payday(&s, id, 1, &[&b]), [3]);
    assert_eq!(payday(&s, id, 2, &[&b]), [2]);
    assert_eq!(payday(&s, id, 3, &[&b]), [0]);
}

#[test]
fn a_cut_can_be_taken_back() {
    let s = Setup::new();
    let id = households(&s);
    let b = s.person(1);
    s.stipend.set_shares(&id, &b, &0);
    assert_eq!(s.stipend.set_shares(&id, &b, &3), 0);
    for n in 0..4 {
        assert_eq!(payday(&s, id, n, &[&b]), [3]);
    }
}

#[test]
fn an_ended_place_no_longer_counts_as_a_promise() {
    let s = Setup::new();
    let id = households(&s);
    let b = s.person(1);
    assert_eq!(s.stipend.set_shares(&id, &b, &1), 2);
    payday(&s, id, 0, &[]);
    payday(&s, id, 1, &[]);
    // The 3 shares ended with payday 1, so 2 shares are more, not fewer.
    assert_eq!(s.stipend.set_shares(&id, &b, &2), 2);
}

#[test]
fn changes_leave_no_empty_places_behind() {
    let s = Setup::new();
    let id = households(&s);
    let b = s.person(1);
    let count = || s.stipend.places(&id).unwrap().len();
    s.stipend.set_shares(&id, &b, &4);
    s.stipend.set_shares(&id, &b, &5);
    assert_eq!(count(), 2);
    s.stipend.set_shares(&id, &b, &0);
    assert_eq!(count(), 2);
}

#[test]
fn a_cut_is_allowed_even_when_the_pot_is_short() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.notice = 2;
    let id = s.create_with(&terms, terms.ceiling * 4);
    s.price(0, 1_000);
    s.stipend.open(&id);
    assert!(s.stipend.state(&id).unwrap().free < terms.ceiling * 4);
    assert_eq!(s.stipend.set_shares(&id, &s.person(0), &0), 3);
}

#[test]
fn a_funder_cannot_add_people_to_eat_up_the_guaranteed_money() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.notice = 2;
    let id = s.create_with(&terms, terms.ceiling * 4);
    let own_account = Address::generate(&s.env);
    assert_eq!(
        s.stipend.try_set_shares(&id, &own_account, &1),
        Err(Ok(Error::PotTooLow))
    );
    s.stipend.fund(&id, &s.funder, &(terms.ceiling * 2));
    assert_eq!(s.stipend.set_shares(&id, &own_account, &1), 0);
}

#[test]
fn nobody_can_join_a_programme_that_is_ending() {
    let s = Setup::new();
    let id = households(&s);
    s.stipend.close(&id);
    assert_eq!(
        s.stipend.try_set_shares(&id, &s.person(0), &9),
        Err(Ok(Error::Closing))
    );
}

#[test]
fn only_the_funder_can_change_people() {
    let s = Setup::new();
    let id = households(&s);
    s.env.set_auths(&[]);
    assert!(s.stipend.try_set_shares(&id, &s.person(0), &9).is_err());
}

#[test]
fn rejects_people_who_cannot_be_paid() {
    let s = Setup::new();
    let id = s.create(0);
    let nobody = Address::generate(&s.env);
    let itself = s.stipend.address.clone();
    let change = |who: &Address, shares: u32| s.stipend.try_set_shares(&id, who, &shares);
    assert_eq!(change(&nobody, 0), Err(Ok(Error::NotRecipient)));
    assert_eq!(change(&itself, 1), Err(Ok(Error::BadTerms)));
    assert_eq!(change(&nobody, 10_001), Err(Ok(Error::BadTerms)));
    assert_eq!(change(&nobody, 10_000), Ok(Ok(0)));

    let person = |address: &Address, shares: u32| Person {
        address: address.clone(),
        shares,
    };
    let (a, b) = (s.person(0), s.person(1));
    for bad in [
        vec![&s.env],
        vec![&s.env, person(&a, 1), person(&b, 1), person(&a, 2)],
        vec![&s.env, person(&a, 0)],
        vec![&s.env, person(&a, 10_001)],
        vec![&s.env, person(&itself, 1)],
    ] {
        assert_eq!(
            s.stipend.try_create(&s.terms(), &bad, &0),
            Err(Ok(Error::BadTerms))
        );
    }
}

/// A token that keeps 1% of every transfer for itself.
#[contract]
struct FeeToken;

#[contractimpl]
impl FeeToken {
    pub fn balance(env: Env, id: Address) -> i128 {
        env.storage().persistent().get(&id).unwrap_or(0)
    }

    pub fn transfer(env: Env, from: Address, to: Address, amount: i128) {
        let left = Self::balance(env.clone(), from.clone()) - amount;
        env.storage().persistent().set(&from, &left);
        let arrives = Self::balance(env.clone(), to.clone()) + amount * 99 / 100;
        env.storage().persistent().set(&to, &arrives);
    }
}

#[test]
fn a_token_that_delivers_less_than_it_says_is_refused() {
    let s = Setup::new();
    let mut terms = s.terms();
    terms.token = s.env.register(FeeToken, ());
    assert_eq!(
        s.stipend.try_create(&terms, &s.singles(), &(BASE * 12)),
        Err(Ok(Error::BadAmount))
    );
    let id = s.create_with(&terms, 0);
    assert_eq!(
        s.stipend.try_fund(&id, &s.funder, &(1_000 * UNIT)),
        Err(Ok(Error::BadAmount))
    );
    assert_eq!(s.stipend.state(&id).unwrap().free, 0);
}

#[test]
fn views_answer_none_for_an_unknown_programme() {
    let s = Setup::new();
    assert_eq!(s.stipend.terms(&7), None);
    assert_eq!(s.stipend.places(&7), None);
    assert_eq!(s.stipend.worst_case(&7), None);
    assert_eq!(s.stipend.guaranteed(&7), None);
    assert_eq!(s.stipend.payday(&7, &0), None);
}

#[test]
fn a_programme_is_kept_for_at_least_ninety_days() {
    let s = Setup::new();
    let id = s.create(0);
    let ttl = s.env.as_contract(&s.stipend.address, || {
        s.env.storage().persistent().get_ttl(&Key::Terms(id))
    });
    assert_eq!(ttl, 90 * 24 * 60 * 60 / 5);
}

#[test]
fn using_a_programme_in_time_keeps_it_for_another_ninety_days() {
    let s = Setup::new();
    let id = s.create(0);
    s.env
        .ledger()
        .with_mut(|l| l.sequence_number += 40 * 17_280);
    s.stipend.fund(&id, &s.funder, &UNIT);
    let ttl = s.env.as_contract(&s.stipend.address, || {
        s.env.storage().persistent().get_ttl(&Key::Terms(id))
    });
    assert_eq!(ttl, 90 * 17_280);
}
