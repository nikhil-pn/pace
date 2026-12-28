use soroban_sdk::{contracterror, contracttype, Address, Symbol, Vec};

/// SEP-40 asset identifier, declared here so the contract depends on the
/// standard and not on one feed.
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

/// What the funder promises. Fixed when the programme is created.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Terms {
    pub funder: Address,
    /// Token paid out. It should be in the currency the feed prices goods in.
    pub token: Address,
    pub feed: Address,
    pub asset: Asset,
    /// Price timestamps of the paydays, in ascending order.
    pub paydays: Vec<u64>,
    pub recipients: Vec<Address>,
    /// Amount per person while the price is where it started.
    pub base: i128,
    pub floor: i128,
    pub ceiling: i128,
    /// Largest change from one payday to the next, in basis points.
    pub max_step_bps: u32,
    /// Seconds to wait for a silent feed before paying the last amount again.
    pub grace: u64,
    /// Oldest price a payday may use, in seconds before the payday. An older one
    /// counts as no price.
    pub max_price_age: u64,
}

/// Progress and money of one programme.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct State {
    /// Number of paydays opened so far; also the index of the next one.
    pub opened: u32,
    /// Money not yet promised to anyone.
    pub free: i128,
    /// Price at the first payday that had one. 0 until then.
    pub start_price: i128,
    pub last_amount: i128,
    /// Ledger time of creation or of the last opened payday.
    pub last_opened_at: u64,
    pub closed: bool,
}

/// Why a payday pays what it pays.
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Reason {
    /// The amount follows the price exactly.
    Followed = 0,
    /// Held back by `max_step_bps`.
    StepLimited = 1,
    /// Raised to `floor`.
    Floor = 2,
    /// Cut to `ceiling`.
    Ceiling = 3,
    /// The feed refused this round, so the last amount is paid again.
    FeedRefused = 4,
    /// No usable price came within `grace`, so the last amount is paid again.
    FeedSilent = 5,
}

/// One opened payday. Never changes once written.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Payday {
    pub timestamp: u64,
    pub amount: i128,
    /// Price used, or 0 when the feed gave none.
    pub price: i128,
    pub reason: Reason,
}

#[contracttype]
#[derive(Clone)]
pub(crate) enum Key {
    /// Number of programmes created.
    Count,
    Terms(u32),
    State(u32),
    Payday(u32, u32),
    /// Present once a recipient was paid for a payday.
    Paid(u32, u32, Address),
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    UnknownProgramme = 1,
    BadTerms = 2,
    BadAmount = 3,
    Closed = 4,
    /// Every payday has been opened.
    Finished = 5,
    /// The payday's date has not come yet.
    TooEarly = 6,
    /// The feed has not decided this round and the grace time is still running.
    FeedPending = 7,
    /// Not enough money for everyone, so nobody is paid until it is topped up.
    PotTooLow = 8,
    PaydayNotOpen = 9,
    NotRecipient = 10,
    AlreadyPaid = 11,
}
