//! Rarity levels for boost NFTs (issue #790).
//!
//! Each token may be assigned a rarity level (`0..=MAX_RARITY`). Only the
//! admin or the minter may set it; anyone may query it.

use soroban_sdk::{contracttype, Env};

use crate::Error;

/// Highest permitted rarity level (0 = common … 4 = legendary).
pub const MAX_RARITY: u32 = 4;

/// Emitted by `set_rarity`. Topics: `(Symbol, token_id)`; data: `(level, ts)`.
pub const TOPIC_RARITY_SET: &str = "RaritySet";
/// Emitted by `get_rarity`. Topics: `(Symbol, token_id)`; data: `(level, ts)`.
pub const TOPIC_RARITY_QUERIED: &str = "RarityQueried";

#[contracttype]
#[derive(Clone)]
pub enum RarityKey {
    /// Rarity level by token id. Persistent; TTL bumped on read/write.
    Rarity(u64),
}

pub fn write_rarity(env: &Env, token_id: u64, level: u32) -> Result<(), Error> {
    if level > MAX_RARITY {
        return Err(Error::InvalidRarity);
    }
    let key = RarityKey::Rarity(token_id);
    env.storage().persistent().set(&key, &level);
    extend_persistent_ttl_rarity(env, &key);
    Ok(())
}

pub fn read_rarity(env: &Env, token_id: u64) -> u32 {
    let key = RarityKey::Rarity(token_id);
    let level: u32 = env.storage().persistent().get(&key).unwrap_or(0);
    if env.storage().persistent().has(&key) {
        extend_persistent_ttl_rarity(env, &key);
    }
    level
}

fn extend_persistent_ttl_rarity(env: &Env, key: &RarityKey) {
    const DAY: u32 = 17_280;
    env.storage()
        .persistent()
        .extend_ttl(key, 29 * DAY, 30 * DAY);
}
