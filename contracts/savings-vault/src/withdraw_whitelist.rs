//! Withdrawal address whitelist.
//!
//! # Design
//!
//! The vault admin maintains a global allowlist of addresses that are
//! approved to receive withdrawals. This gives account owners and integrators
//! a way to constrain where funds may leave the vault — for example, to a set
//! of vetted custody or settlement addresses — rather than any arbitrary
//! destination.
//!
//! ## Authorization
//!
//! Only the contract admin may mutate the whitelist, mirroring the lender
//! registry in [`crate::collateral`]: `add_withdraw_address` and
//! `remove_withdraw_address` both require the caller to authenticate *and* to
//! equal the configured admin, otherwise they reject with
//! [`Error::Unauthorized`]. Reads are permissionless.
//!
//! ## Invariants / limits
//!
//! - The whitelist holds at most [`MAX_WHITELIST_SIZE`] entries; adding beyond
//!   that rejects with [`Error::WhitelistFull`].
//! - An address may appear at most once; re-adding rejects with
//!   [`Error::WhitelistEntryExists`].
//! - Removing an address that is not present rejects with [`Error::NotFound`].
//!
//! ## Storage
//!
//! The whitelist is a single bounded `Vec<Address>` kept in instance storage
//! under [`DataKey::WithdrawWhitelist`]. Because it is small and read on
//! withdrawal checks, instance storage (bumped alongside the rest of the
//! instance) is the right fit — the same choice the lender registry makes.

use soroban_sdk::{Address, Env, Vec};

use crate::admin;
use crate::error::Error;
use crate::events::{TOPIC_WITHDRAW_ADDRESS_ADDED, TOPIC_WITHDRAW_ADDRESS_REMOVED};
use crate::storage::{self, extend_instance_ttl};
use crate::types::DataKey;

/// Maximum number of addresses the withdrawal whitelist may hold.
pub const MAX_WHITELIST_SIZE: u32 = 50;

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Load the current whitelist, or an empty vector if none has been set.
fn load(env: &Env) -> Vec<Address> {
    env.storage()
        .instance()
        .get(&DataKey::WithdrawWhitelist)
        .unwrap_or_else(|| Vec::new(env))
}

/// Persist the whitelist.
fn save(env: &Env, list: &Vec<Address>) {
    env.storage()
        .instance()
        .set(&DataKey::WithdrawWhitelist, list);
}

/// Require that `caller` is the configured admin. Mirrors the admin gate used
/// across the admin-only entrypoints.
fn require_admin(env: &Env, caller: &Address) -> Result<(), Error> {
    let admin = storage::get_admin(env).ok_or(Error::NotInitialized)?;
    caller.require_auth();
    if *caller != admin {
        return Err(Error::Unauthorized);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Mutations (admin-only)
// ---------------------------------------------------------------------------

/// Add `address` to the withdrawal-address whitelist. Admin-only.
///
/// - `caller.require_auth()`, and `caller` must be the admin.
/// - Rejects a duplicate with [`Error::WhitelistEntryExists`].
/// - Rejects once the whitelist already holds [`MAX_WHITELIST_SIZE`] entries
///   with [`Error::WhitelistFull`].
/// - Emits `WithdrawAddressAdded`.
pub fn add_withdraw_address(env: &Env, caller: Address, address: Address) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_not_paused(env)?;
    require_admin(env, &caller)?;

    let mut list = load(env);

    if list.iter().any(|a| a == address) {
        return Err(Error::WhitelistEntryExists);
    }
    if list.len() >= MAX_WHITELIST_SIZE {
        return Err(Error::WhitelistFull);
    }

    list.push_back(address.clone());
    save(env, &list);

    env.events().publish(
        (TOPIC_WITHDRAW_ADDRESS_ADDED, address.clone()),
        (address, list.len(), env.ledger().timestamp()),
    );
    Ok(())
}

/// Remove `address` from the withdrawal-address whitelist. Admin-only.
///
/// - `caller.require_auth()`, and `caller` must be the admin.
/// - Rejects with [`Error::NotFound`] if the address is not whitelisted.
/// - Emits `WithdrawAddressRemoved`.
pub fn remove_withdraw_address(env: &Env, caller: Address, address: Address) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_not_paused(env)?;
    require_admin(env, &caller)?;

    let list = load(env);

    // Rebuild the list without `address`; track whether anything was removed.
    let mut remaining: Vec<Address> = Vec::new(env);
    let mut removed = false;
    for entry in list.iter() {
        if entry == address {
            removed = true;
        } else {
            remaining.push_back(entry);
        }
    }

    if !removed {
        return Err(Error::NotFound);
    }

    save(env, &remaining);

    env.events().publish(
        (TOPIC_WITHDRAW_ADDRESS_REMOVED, address.clone()),
        (address, remaining.len(), env.ledger().timestamp()),
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Read-only helpers
// ---------------------------------------------------------------------------

/// The full withdrawal-address whitelist (empty if none configured).
pub fn get_withdraw_whitelist(env: &Env) -> Vec<Address> {
    load(env)
}

/// Whether `address` is on the withdrawal-address whitelist.
pub fn is_withdraw_whitelisted(env: &Env, address: &Address) -> bool {
    load(env).iter().any(|a| a == *address)
}
