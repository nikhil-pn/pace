//! Pure arithmetic of a round, kept apart from storage so it can be read and
//! tested on its own.

use soroban_sdk::Vec;

use crate::types::{ItemResult, Verdict};

pub const BPS: i128 = 10_000;

/// Inserts `value` into an ascending list.
pub fn insert_sorted(list: &mut Vec<i128>, value: i128) {
    let mut at = 0;
    while at < list.len() && list.get_unchecked(at) <= value {
        at += 1;
    }
    list.insert(at, value);
}

/// Median of a non-empty ascending list. For an even count it is the mean of
/// the middle two, rounded down.
pub fn median(sorted: &Vec<i128>) -> i128 {
    let n = sorted.len();
    let high = sorted.get_unchecked(n / 2);
    if n % 2 == 1 {
        high
    } else {
        (sorted.get_unchecked(n / 2 - 1) + high) / 2
    }
}

/// Judges one item. `fresh` holds the fresh prices in ascending order and
/// `answered` counts every price given, fresh or not.
pub fn judge(fresh: &Vec<i128>, answered: u32, quorum: u32, max_spread_bps: u32) -> ItemResult {
    let refuse = |verdict, spread_bps| ItemResult {
        verdict,
        median: 0,
        spread_bps,
    };
    if fresh.len() < quorum {
        return refuse(
            if answered >= quorum {
                Verdict::Stale
            } else {
                Verdict::Missing
            },
            0,
        );
    }
    let mid = median(fresh);
    let gap = fresh.last_unchecked() - fresh.first_unchecked();
    // Rounded up, so a spread just over the limit never rounds down to it.
    let spread = (gap * BPS + mid - 1) / mid;
    let spread_bps = u32::try_from(spread).unwrap_or(u32::MAX);
    if spread_bps > max_spread_bps {
        return refuse(Verdict::Spread, spread_bps);
    }
    ItemResult {
        verdict: Verdict::Accepted,
        median: mid,
        spread_bps,
    }
}
