use soroban_sdk::{contracterror, contracttype, Address, Symbol, Vec};

/// SEP-40 asset identifier. This feed only uses `Other`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Asset {
    Stellar(Address),
    Other(Symbol),
}

/// SEP-40 price record.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PriceData {
    pub price: i128,
    pub timestamp: u64,
}

/// One good in the basket and how much of it the basket holds.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Item {
    pub symbol: Symbol,
    /// Quantity in thousandths of the priced unit: 7500 is 7.5 kg.
    pub qty_milli: u32,
}

/// Rules of the feed. Fixed at deployment; nobody can change them later.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    /// Currency the prices are in, for example `UAH`.
    pub base: Symbol,
    pub decimals: u32,
    /// Round timestamps are multiples of this many seconds.
    pub resolution: u64,
    pub items: Vec<Item>,
    pub reporters: Vec<Address>,
    /// Fresh prices needed per item before a median counts.
    pub quorum: u32,
    /// Largest accepted (max - min) / median, in basis points.
    pub max_spread_bps: u32,
    /// Oldest observation accepted, in seconds before the round timestamp.
    pub max_age: u64,
    /// Seconds after the first report during which the other reporters may still
    /// answer. An incomplete round can only be settled once this has passed.
    pub window: u64,
}

/// What one reporter said for one round. A price of 0 means "I have none".
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Report {
    pub observed_at: u64,
    pub prices: Vec<i128>,
}

/// Verdict on one item in one round.
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Verdict {
    Accepted = 0,
    /// Fewer than `quorum` reporters gave a price.
    Missing = 1,
    /// Enough prices arrived, but too few were fresh.
    Stale = 2,
    /// Fresh prices were further apart than `max_spread_bps`.
    Spread = 3,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemResult {
    pub verdict: Verdict,
    /// Median price, or 0 when the item was refused.
    pub median: i128,
    /// Measured spread in basis points (0 when there was no quorum).
    pub spread_bps: u32,
}

/// A settled round. It never changes once written.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Round {
    pub timestamp: u64,
    pub items: Vec<ItemResult>,
    /// Cost of the whole basket, or 0 when any item was refused.
    pub basket: i128,
    /// Timestamp of the previously settled round, 0 for the first.
    pub previous: u64,
    /// Ledger time of settlement.
    pub settled_at: u64,
}

#[contracttype]
#[derive(Clone)]
pub(crate) enum Key {
    Config,
    /// Timestamp of the newest settled round.
    Latest,
    /// Ledger time at which a round received its first report.
    Opened(u64),
    Report(u64, Address),
    Round(u64),
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    BadConfig = 1,
    NotReporter = 2,
    BadTimestamp = 3,
    /// The round is older than, or equal to, one that is already settled.
    RoundClosed = 4,
    AlreadyReported = 5,
    WrongItemCount = 6,
    /// Negative, or above [`crate::MAX_PRICE`].
    PriceOutOfRange = 7,
    /// The observation is dated after the round or after the current ledger.
    FromTheFuture = 8,
    NothingReported = 9,
    /// Not everyone has reported and the reporting window is still open.
    WindowOpen = 10,
}
