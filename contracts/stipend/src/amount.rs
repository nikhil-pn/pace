//! How a price becomes a payout. Pure arithmetic, no storage.

use crate::types::{Reason, Terms};

const BPS: i128 = 10_000;

/// Amount for a payday with an accepted price.
///
/// `base * price / start_price`, moved at most `max_step_bps` away from the last
/// amount, then kept between `floor` and `ceiling`. The last limit that changed
/// the number is the reason reported. `None` on overflow.
pub fn follow(
    terms: &Terms,
    last_amount: i128,
    start_price: i128,
    price: i128,
) -> Option<(i128, Reason)> {
    let target = terms.base.checked_mul(price)?.checked_div(start_price)?;
    let step = last_amount.checked_mul(i128::from(terms.max_step_bps))? / BPS;
    let stepped = target.clamp(
        last_amount.checked_sub(step)?,
        last_amount.checked_add(step)?,
    );
    let amount = stepped.clamp(terms.floor, terms.ceiling);
    let reason = if amount < stepped {
        Reason::Ceiling
    } else if amount > stepped {
        Reason::Floor
    } else if stepped != target {
        Reason::StepLimited
    } else {
        Reason::Followed
    };
    Some((amount, reason))
}
