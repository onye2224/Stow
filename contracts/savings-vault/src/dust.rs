//! Dust collection sweep (#704).
//!
//! "Dust" is any flexible-account balance at or below the admin-configured
//! [`DustConfig::threshold`].  The admin first calls [`set_dust_threshold`]
//! to record the threshold (in token stroops) and the address that will
//! receive swept balances.  An account owner can then call [`sweep_dust`] to
//! transfer their own dust balance out of the vault to that recipient and
//! zero the account.
//!
//! ## Configuration
//!
//! [`set_dust_threshold`] is admin-only.  It stores a [`DustConfig`] in
//! instance storage.  Validation rules:
//!
//! - `threshold` must be > 0 (errors [`Error::InvalidParameters`]).
//! - `recipient` is any valid address.
//!
//! A second call overwrites the previous configuration; there is no concept
//! of "unset after set".
//!
//! ## Sweeping dust
//!
//! [`sweep_dust`] requires `owner.require_auth()` — only the account owner
//! can direct their own funds to the dust recipient.  The following
//! invariants are checked before the transfer:
//!
//! 1. A dust configuration must exist (errors [`Error::DustThresholdNotSet`]).
//! 2. The owner must have a flexible account (errors [`Error::NotFound`]).
//! 3. The account balance must be > 0 (errors [`Error::InsufficientBalance`]).
//! 4. The balance must be ≤ [`DustConfig::threshold`] (errors
//!    [`Error::BalanceAboveDustThreshold`]).
//!
//! On success the entire balance is transferred to the configured recipient,
//! the account balance is set to zero, and a [`TOPIC_DUST_SWEPT`] event is
//! emitted.
//!
//! ## Events
//!
//! - [`TOPIC_DUST_THRESHOLD_SET`] — emitted by `set_dust_threshold`.
//! - [`TOPIC_DUST_SWEPT`]         — emitted by `sweep_dust`.

use soroban_sdk::{Address, Env};

use crate::admin;
use crate::error::Error;
use crate::events::{TOPIC_DUST_SWEPT, TOPIC_DUST_THRESHOLD_SET};
use crate::storage::{self, extend_instance_ttl, extend_persistent_ttl};
use crate::types::{DataKey, DustConfig, FlexibleAccount};

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/// Return the current dust configuration, or `None` if
/// [`set_dust_threshold`] has never been called.
pub fn get_dust_config(env: &Env) -> Option<DustConfig> {
    env.storage().instance().get(&DataKey::DustConfig)
}

/// Configure (or update) the dust threshold and sweep recipient. Admin-only.
///
/// # Errors
///
/// - [`Error::Unauthorized`]      — `caller` is not the current admin.
/// - [`Error::InvalidParameters`] — `threshold` is `0` or negative.
pub fn set_dust_threshold(
    env: &Env,
    caller: Address,
    threshold: i128,
    recipient: Address,
) -> Result<(), Error> {
    extend_instance_ttl(env);

    let current_admin = admin::admin(env)?;
    caller.require_auth();
    if caller != current_admin {
        return Err(Error::Unauthorized);
    }

    if threshold <= 0 {
        return Err(Error::InvalidParameters);
    }

    let config = DustConfig {
        threshold,
        recipient: recipient.clone(),
    };
    env.storage()
        .instance()
        .set(&DataKey::DustConfig, &config);

    env.events().publish(
        (TOPIC_DUST_THRESHOLD_SET,),
        (caller, threshold, recipient, env.ledger().timestamp()),
    );

    Ok(())
}

// ---------------------------------------------------------------------------
// Sweeping
// ---------------------------------------------------------------------------

/// Sweep the caller's flexible-account balance to the configured dust
/// recipient, if the balance qualifies as dust.
///
/// Requires `owner.require_auth()`.  The entire balance is transferred and
/// the account balance is set to zero.  Returns the swept amount.
///
/// # Errors
///
/// - [`Error::DustThresholdNotSet`]      — [`set_dust_threshold`] has never
///                                         been called.
/// - [`Error::NotFound`]                 — `owner` has no flexible account.
/// - [`Error::InsufficientBalance`]      — the account balance is zero.
/// - [`Error::BalanceAboveDustThreshold`] — the balance exceeds the
///                                          configured threshold.
pub fn sweep_dust(env: &Env, owner: Address) -> Result<i128, Error> {
    extend_instance_ttl(env);
    admin::require_not_paused(env)?;
    owner.require_auth();

    // 1. Dust must be configured.
    let config = get_dust_config(env).ok_or(Error::DustThresholdNotSet)?;

    // 2. Owner must have a flexible account.
    let flex_key = DataKey::Flexible(owner.clone());
    let mut account: FlexibleAccount = env
        .storage()
        .persistent()
        .get(&flex_key)
        .ok_or(Error::NotFound)?;
    extend_persistent_ttl(env, &flex_key);

    // 3. Balance must be positive.
    if account.balance <= 0 {
        return Err(Error::InsufficientBalance);
    }

    // 4. Balance must be within the dust threshold.
    if account.balance > config.threshold {
        return Err(Error::BalanceAboveDustThreshold);
    }

    let swept = account.balance;
    let now = env.ledger().timestamp();

    // 5. Zero the account balance and persist.
    account.balance = 0;
    account.updated_at = now;
    env.storage().persistent().set(&flex_key, &account);
    extend_persistent_ttl(env, &flex_key);

    // 6. Transfer the swept amount to the configured recipient.
    storage::transfer_out(env, &config.recipient, swept)?;

    env.events().publish(
        (TOPIC_DUST_SWEPT, owner.clone()),
        (owner, swept, config.recipient, now),
    );

    Ok(swept)
}
