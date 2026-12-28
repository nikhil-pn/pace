//! How a price becomes a payout. Pure arithmetic, no storage.

use crate::types::{Reason, Terms};

const BPS: i128 = 10_000;

/// Amount for a payday with an accepted price.
///
/// The target is `base * price / start_price`. While it is less than
/// `trigger_bps` away from the last amount, the last amount stays. Otherwise the
/// amount moves towards the target by at most `max_step_bps`, and is then kept
/// between `floor` and `ceiling`. The last rule that changed the number is the
/// reason reported. `None` when the price is too large to calculate with.
pub fn follow(
    terms: &Terms,
    last_amount: i128,
    start_price: i128,
    price: i128,
) -> Option<(i128, Reason)> {
    let target = terms.base.checked_mul(price)?.checked_div(start_price)?;
    let gap = target.checked_sub(last_amount)?.checked_abs()?;
    let trigger = last_amount.checked_mul(i128::from(terms.trigger_bps))?;
    if gap > 0 && gap.checked_mul(BPS)? < trigger {
        return Some((last_amount, Reason::BelowTrigger));
    }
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
