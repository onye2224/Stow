//! Multi-token deposit support — issue #706.
//!
//! Allows the admin to configure additional tokens that the vault accepts
//! for deposits, beyond the primary token set at `initialize`.
//!
//! # Design
//!
//! - `add_supported_token` registers a token address. The primary vault
//!   token is always implicitly supported and need not (and cannot) be
//!   added again.
//! - `remove_supported_token` deregisters a previously added token. The
//!   primary vault token cannot be removed.
//! - The supported-token list is stored under `DataKey::SupportedTokens`
//!   as a `Vec<Address>` in persistent storage so it survives beyond the
//!   instance lifetime and can be queried cheaply.
//! - Both mutating functions require the admin to authenticate.
//! - `TokenAdded` and `TokenRemoved` events are emitted on each successful
//!   mutation.
//!
//! # Limits / invariants
//!
//! - At most [`MAX_SUPPORTED_TOKENS`] extra tokens may be registered at
//!   once (not counting the primary token). This caps the per-call storage
//!   read/write cost for the list.
//! - A token address may appear in the list at most once (idempotency
//!   would silently inflate the list; we reject duplicates instead so the
//!   caller gets clear feedback).
//! - The primary vault token (`DataKey::Token`) is always considered
//!   supported and is never stored in the extra-token list.

use soroban_sdk::{Address, Env, Vec};

use crate::error::Error;
use crate::events::{TOPIC_TOKEN_ADDED, TOPIC_TOKEN_REMOVED};
use crate::storage::{self, extend_instance_ttl, extend_persistent_ttl};
use crate::types::DataKey;

/// Maximum number of *extra* tokens (beyond the primary) that may be
/// registered. Keeps the per-call cost of reading/writing the list bounded.
pub const MAX_SUPPORTED_TOKENS: u32 = 20;

// ---------------------------------------------------------------------------
// Internal storage helpers
// ---------------------------------------------------------------------------

/// Read the extra-token list from persistent storage. Returns an empty
/// `Vec` when no extra tokens have been added yet.
fn load_tokens(env: &Env) -> Vec<Address> {
    env.storage()
        .persistent()
        .get(&DataKey::SupportedTokens)
        .unwrap_or_else(|| Vec::new(env))
}

/// Write the extra-token list back to persistent storage and bump its TTL.
fn save_tokens(env: &Env, tokens: &Vec<Address>) {
    env.storage()
        .persistent()
        .set(&DataKey::SupportedTokens, tokens);
    extend_persistent_ttl(env, &DataKey::SupportedTokens);
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Return the primary vault token plus all extra tokens registered via
/// [`add_supported_token`]. The primary token is always the first element.
///
/// No auth required — the list is public read.
pub fn get_supported_tokens(env: &Env) -> Vec<Address> {
    let mut result = Vec::new(env);

    if let Some(primary) = storage::get_token(env) {
        result.push_back(primary);
    }

    for token in load_tokens(env).iter() {
        result.push_back(token);
    }

    result
}

/// Return `true` if `token` is the primary vault token or has been
/// registered via [`add_supported_token`].
pub fn is_supported(env: &Env, token: &Address) -> bool {
    if storage::get_token(env).as_ref() == Some(token) {
        return true;
    }
    load_tokens(env).iter().any(|t| t == *token)
}

/// Register `token` as an extra supported token for the vault.
///
/// - Requires auth from the current admin.
/// - Errors [`Error::NotInitialized`] if the vault has not been initialized.
/// - Errors [`Error::InvalidParameters`] if `token` is the primary vault
///   token (it is always supported; adding it again is not meaningful).
/// - Errors [`Error::TokenAlreadySupported`] if `token` is already in the
///   extra-token list.
/// - Errors [`Error::TooManySupportedTokens`] when [`MAX_SUPPORTED_TOKENS`]
///   extra tokens are already registered.
/// - Emits a `token_added` event.
pub fn add_supported_token(env: &Env, caller: Address, token: Address) -> Result<(), Error> {
    extend_instance_ttl(env);

    let admin = storage::get_admin(env).ok_or(Error::NotInitialized)?;
    caller.require_auth();
    if caller != admin {
        return Err(Error::Unauthorized);
    }

    // The primary token is implicitly supported — adding it again is an error.
    if storage::get_token(env).as_ref() == Some(&token) {
        return Err(Error::InvalidParameters);
    }

    let mut tokens = load_tokens(env);

    // Reject duplicates.
    if tokens.iter().any(|t| t == token) {
        return Err(Error::TokenAlreadySupported);
    }

    // Enforce the per-vault cap.
    if tokens.len() >= MAX_SUPPORTED_TOKENS {
        return Err(Error::TooManySupportedTokens);
    }

    tokens.push_back(token.clone());
    save_tokens(env, &tokens);

    env.events().publish(
        (TOPIC_TOKEN_ADDED, token.clone()),
        (caller, token, env.ledger().timestamp()),
    );

    Ok(())
}

/// Remove a previously registered extra token from the supported-token list.
///
/// - Requires auth from the current admin.
/// - Errors [`Error::NotInitialized`] if the vault has not been initialized.
/// - Errors [`Error::InvalidParameters`] if `token` is the primary vault
///   token (the primary token cannot be removed).
/// - Errors [`Error::NotFound`] if `token` is not in the extra-token list.
/// - Emits a `token_removed` event.
pub fn remove_supported_token(env: &Env, caller: Address, token: Address) -> Result<(), Error> {
    extend_instance_ttl(env);

    let admin = storage::get_admin(env).ok_or(Error::NotInitialized)?;
    caller.require_auth();
    if caller != admin {
        return Err(Error::Unauthorized);
    }

    // The primary token cannot be removed.
    if storage::get_token(env).as_ref() == Some(&token) {
        return Err(Error::InvalidParameters);
    }

    let tokens = load_tokens(env);
    let mut updated: Vec<Address> = Vec::new(env);
    let mut found = false;

    for t in tokens.iter() {
        if t == token {
            found = true;
        } else {
            updated.push_back(t);
        }
    }

    if !found {
        return Err(Error::NotFound);
    }

    save_tokens(env, &updated);

    env.events().publish(
        (TOPIC_TOKEN_REMOVED, token.clone()),
        (caller, token, env.ledger().timestamp()),
    );

    Ok(())
}
