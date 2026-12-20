//! Emergency admin pause.
//!
//! A single boolean flag (`DataKey::Paused`, instance storage) that an admin
//! can flip to freeze the vault during an incident. While paused, every
//! mutating entrypoint rejects with [`Error::Paused`] via the
//! [`require_not_paused`] guard that each module calls at its top; reads stay
//! available so balances remain inspectable. Emergency withdrawals
//! (see [`crate::locked::emergency_withdraw`]) deliberately skip the guard so
//! custodied funds stay reachable even while paused.
//!
//! The flag is seeded to `false` in `admin::initialize` and defaults to
//! `false` if never written, so the vault is unpaused out of the box.

use soroban_sdk::{Address, Env};

use crate::admin::admin;
use crate::error::Error;
use crate::events::{TOPIC_PAUSED, TOPIC_UNPAUSED};
use crate::storage::extend_instance_ttl;
use crate::types::DataKey;

/// Set the emergency-pause flag. Admin-only.
///
/// While paused, mutating entrypoints reject with [`Error::Paused`]; reads
/// remain available. Emergency withdrawals are exempt from the pause guard so
/// funds stay accessible during an incident. Emits a `paused` or `unpaused`
/// event (data `(caller, timestamp)`) depending on the new value.
///
/// - Requires `require_auth` from the caller.
/// - Errors [`Error::NotInitialized`] before `initialize`.
/// - Errors [`Error::Unauthorized`] if the caller is not the admin.
pub fn set_paused(env: &Env, caller: Address, paused: bool) -> Result<(), Error> {
    extend_instance_ttl(env);

    let current_admin = admin(env)?;
    caller.require_auth();
    if caller != current_admin {
        return Err(Error::Unauthorized);
    }

    env.storage().instance().set(&DataKey::Paused, &paused);

    let topic = if paused { TOPIC_PAUSED } else { TOPIC_UNPAUSED };
    env.events()
        .publish((topic,), (caller, env.ledger().timestamp()));

    Ok(())
}

/// Pause the vault. Admin-only. Equivalent to `set_paused(caller, true)`;
/// emits a `paused` event.
pub fn pause(env: &Env, caller: Address) -> Result<(), Error> {
    set_paused(env, caller, true)
}

/// Unpause the vault. Admin-only. Equivalent to `set_paused(caller, false)`;
/// emits an `unpaused` event.
pub fn unpause(env: &Env, caller: Address) -> Result<(), Error> {
    set_paused(env, caller, false)
}

/// Whether the vault is currently paused. Defaults to `false` if unset.
pub fn is_paused(env: &Env) -> bool {
    env.storage()
        .instance()
        .get(&DataKey::Paused)
        .unwrap_or(false)
}

/// Guard for mutating entrypoints: returns [`Error::Paused`] while paused.
pub fn require_not_paused(env: &Env) -> Result<(), Error> {
    if is_paused(env) {
        return Err(Error::Paused);
    }
    Ok(())
}
