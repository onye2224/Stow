//! Boost expiry for boost NFTs (issue #778).
//!
//! Admin or minter may set a ledger-timestamp expiry on a token's boost.
//! `check_boost_expiry` reports whether it has expired and emits
//! `BoostExpired` when it has.

use soroban_sdk::{contracttype, Env};

use crate::Error;

/// Emitted by `set_boost_expiry`. Topics: `(topic, token_id)`. Data: `(expires_at, timestamp)`.
pub const TOPIC_BOOST_EXPIRY_SET: &str = "BoostExpirySet";
/// Emitted by `check_boost_expiry` when expired. Topics: `(topic, token_id)`. Data: `(expires_at, timestamp)`.
pub const TOPIC_BOOST_EXPIRED: &str = "BoostExpired";

#[contracttype]
#[derive(Clone)]
pub enum ExpiryKey {
    /// Expiry timestamp for a token. Persistent; TTL bumped on read/write.
    Expiry(u64),
}

fn bump(env: &Env, key: &ExpiryKey) {
    const DAY: u32 = 17_280;
    env.storage().persistent().extend_ttl(key, 29 * DAY, 30 * DAY);
}

/// Store `expires_at` for `token_id`. Must be strictly in the future.
pub fn write_expiry(env: &Env, token_id: u64, expires_at: u64) -> Result<(), Error> {
    if expires_at <= env.ledger().timestamp() {
        return Err(Error::InvalidExpiry);
    }
    let key = ExpiryKey::Expiry(token_id);
    env.storage().persistent().set(&key, &expires_at);
    bump(env, &key);
    Ok(())
}

pub fn read_expiry(env: &Env, token_id: u64) -> Option<u64> {
    let key = ExpiryKey::Expiry(token_id);
    let v: Option<u64> = env.storage().persistent().get(&key);
    if v.is_some() {
        bump(env, &key);
    }
    v
}
