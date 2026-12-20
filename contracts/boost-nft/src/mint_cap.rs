//! Minting cap for boost NFTs (issue #783).
//!
//! The admin may set a cap on total supply. `check_mint_cap` reports whether
//! the cap has been reached and emits `MintCapReached` when it has.

use soroban_sdk::{contracttype, Env};

use crate::Error;

/// Emitted by `set_mint_cap`. Data: `(cap, timestamp)`.
pub const TOPIC_MINT_CAP_SET: &str = "MintCapSet";
/// Emitted by `check_mint_cap` when supply >= cap. Data: `(cap, supply, timestamp)`.
pub const TOPIC_MINT_CAP_REACHED: &str = "MintCapReached";

#[contracttype]
#[derive(Clone)]
pub enum MintCapKey {
    /// Maximum total supply. Persistent; TTL bumped on read/write.
    Cap,
}

fn bump(env: &Env) {
    const DAY: u32 = 17_280;
    env.storage()
        .persistent()
        .extend_ttl(&MintCapKey::Cap, 29 * DAY, 30 * DAY);
}

pub fn write_cap(env: &Env, cap: u64, supply: u64) -> Result<(), Error> {
    if cap == 0 || cap < supply {
        return Err(Error::InvalidMintCap);
    }
    env.storage().persistent().set(&MintCapKey::Cap, &cap);
    bump(env);
    Ok(())
}

pub fn read_cap(env: &Env) -> Option<u64> {
    let cap: Option<u64> = env.storage().persistent().get(&MintCapKey::Cap);
    if cap.is_some() {
        bump(env);
    }
    cap
}
