//! Transfer restrictions for boost NFTs (issue #779).
//!
//! The admin may lock a token against transfer until a future timestamp.
//! `check_transfer` reports whether the token is currently transferable.
//! The restriction is advisory state for integrators; `transfer` itself is
//! unchanged.

use soroban_sdk::{contracttype, Env};

use crate::Error;

/// Emitted by `set_transfer_restriction`. Topics: `(Symbol, token_id)`;
/// data: `(locked_until, timestamp)`.
pub const TOPIC_RESTRICTION_SET: &str = "TransferRestrictionSet";
/// Emitted by `check_transfer`. Topics: `(Symbol, token_id)`;
/// data: `(allowed, timestamp)`.
pub const TOPIC_TRANSFER_CHECKED: &str = "TransferChecked";

#[contracttype]
#[derive(Clone)]
pub enum RestrictKey {
    /// Timestamp until which the token is locked. Persistent; TTL bumped.
    LockedUntil(u64),
}

fn bump(env: &Env, key: &RestrictKey) {
    const DAY: u32 = 17_280;
    env.storage().persistent().extend_ttl(key, 29 * DAY, 30 * DAY);
}

pub fn write_lock(env: &Env, token_id: u64, locked_until: u64) -> Result<(), Error> {
    if locked_until <= env.ledger().timestamp() {
        return Err(Error::InvalidRestriction);
    }
    let key = RestrictKey::LockedUntil(token_id);
    env.storage().persistent().set(&key, &locked_until);
    bump(env, &key);
    Ok(())
}

/// True when the token has no lock, or the lock has expired.
pub fn is_transferable(env: &Env, token_id: u64) -> bool {
    let key = RestrictKey::LockedUntil(token_id);
    match env.storage().persistent().get::<_, u64>(&key) {
        Some(until) => {
            bump(env, &key);
            env.ledger().timestamp() >= until
        }
        None => true,
    }
}
