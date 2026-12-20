//! Multi-token deposit support tests (#706).

use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger, LedgerInfo},
    Address, Env, IntoVal,
};

use crate::error::Error;
use crate::events::{TOPIC_TOKEN_ADDED, TOPIC_TOKEN_REMOVED};
use crate::{SavingsVault, SavingsVaultClient};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

struct Ctx<'a> {
    env: &'a Env,
    client: SavingsVaultClient<'a>,
    admin: Address,
    /// The primary vault token set at `initialize`.
    primary_token: Address,
}

fn ctx(env: &Env) -> Ctx<'_> {
    env.mock_all_auths();
    let client = SavingsVaultClient::new(env, &env.register(SavingsVault, ()));
    let admin = Address::generate(env);
    let primary_token = env
        .register_stellar_asset_contract_v2(Address::generate(env))
        .address();
    client.initialize(&admin, &primary_token);
    Ctx { env, client, admin, primary_token }
}

fn set_time(env: &Env, timestamp: u64) {
    env.ledger().set(LedgerInfo {
        timestamp,
        protocol_version: 22,
        sequence_number: env.ledger().sequence() + 1,
        network_id: Default::default(),
        base_reserve: 10,
        min_temp_entry_ttl: 10,
        min_persistent_entry_ttl: 10,
        max_entry_ttl: 3_110_400,
    });
}

// ---------------------------------------------------------------------------
// add_supported_token — success
// ---------------------------------------------------------------------------

/// An authorized admin can add a new token; it appears in `get_supported_tokens`.
#[test]
fn add_supported_token_succeeds_for_authorized_caller() {
    let env = Env::default();
    let c = ctx(&env);
    let extra = Address::generate(&env);

    c.client.add_supported_token(&c.admin, &extra);

    let list = c.client.get_supported_tokens();
    // Primary is always first; the new token follows.
    assert_eq!(list.len(), 2);
    assert_eq!(list.get(0).unwrap(), c.primary_token);
    assert_eq!(list.get(1).unwrap(), extra);
}

/// Adding a second distinct token grows the list to three entries.
#[test]
fn add_supported_token_accumulates_multiple_tokens() {
    let env = Env::default();
    let c = ctx(&env);
    let t1 = Address::generate(&env);
    let t2 = Address::generate(&env);

    c.client.add_supported_token(&c.admin, &t1);
    c.client.add_supported_token(&c.admin, &t2);

    let list = c.client.get_supported_tokens();
    assert_eq!(list.len(), 3);
}

// ---------------------------------------------------------------------------
// add_supported_token — authorization
// ---------------------------------------------------------------------------

/// A non-admin caller is rejected with `Unauthorized`.
#[test]
fn add_supported_token_rejects_unauthorized_caller() {
    let env = Env::default();
    let c = ctx(&env);
    let stranger = Address::generate(&env);
    let extra = Address::generate(&env);

    let result = c.client.try_add_supported_token(&stranger, &extra);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

// ---------------------------------------------------------------------------
// add_supported_token — invalid inputs
// ---------------------------------------------------------------------------

/// Adding the primary vault token is rejected with `InvalidParameters`.
#[test]
fn add_supported_token_rejects_primary_token() {
    let env = Env::default();
    let c = ctx(&env);

    let result = c
        .client
        .try_add_supported_token(&c.admin, &c.primary_token);
    assert_eq!(result, Err(Ok(Error::InvalidParameters)));
}

/// Adding a token that is already in the list is rejected with
/// `TokenAlreadySupported`.
#[test]
fn add_supported_token_rejects_duplicate() {
    let env = Env::default();
    let c = ctx(&env);
    let extra = Address::generate(&env);

    c.client.add_supported_token(&c.admin, &extra);

    let result = c.client.try_add_supported_token(&c.admin, &extra);
    assert_eq!(result, Err(Ok(Error::TokenAlreadySupported)));
}

/// Once the cap is reached, adding another token errors `TooManySupportedTokens`.
#[test]
fn add_supported_token_rejects_when_cap_reached() {
    let env = Env::default();
    let c = ctx(&env);

    // Fill up to the cap (20 extra tokens).
    for _ in 0..crate::multi_token::MAX_SUPPORTED_TOKENS {
        let t = Address::generate(&env);
        c.client.add_supported_token(&c.admin, &t);
    }

    let one_more = Address::generate(&env);
    let result = c.client.try_add_supported_token(&c.admin, &one_more);
    assert_eq!(result, Err(Ok(Error::TooManySupportedTokens)));
}

// ---------------------------------------------------------------------------
// add_supported_token — event
// ---------------------------------------------------------------------------

/// `add_supported_token` emits a `token_added` event with the correct fields.
#[test]
fn add_supported_token_emits_token_added_event() {
    let env = Env::default();
    let c = ctx(&env);
    set_time(&env, 1_000_000);

    let extra = Address::generate(&env);
    c.client.add_supported_token(&c.admin, &extra);

    let events = env.events().all();
    let (_, topics, data) = events.last().unwrap().clone();

    let expected_topics: soroban_sdk::Vec<soroban_sdk::Val> =
        (TOPIC_TOKEN_ADDED, extra.clone()).into_val(&env);
    let decoded: (Address, Address, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();

    assert_eq!(topics, expected_topics);
    assert_eq!(decoded.0, c.admin);
    assert_eq!(decoded.1, extra);
    assert_eq!(decoded.2, 1_000_000u64);
}

// ---------------------------------------------------------------------------
// remove_supported_token — success
// ---------------------------------------------------------------------------

/// `remove_supported_token` removes the token from the list.
#[test]
fn remove_supported_token_removes_the_token() {
    let env = Env::default();
    let c = ctx(&env);
    let extra = Address::generate(&env);

    c.client.add_supported_token(&c.admin, &extra);
    assert_eq!(c.client.get_supported_tokens().len(), 2);

    c.client.remove_supported_token(&c.admin, &extra);

    let list = c.client.get_supported_tokens();
    assert_eq!(list.len(), 1);
    assert_eq!(list.get(0).unwrap(), c.primary_token);
}

/// Removing one of two extra tokens leaves the other intact.
#[test]
fn remove_supported_token_leaves_other_tokens_intact() {
    let env = Env::default();
    let c = ctx(&env);
    let t1 = Address::generate(&env);
    let t2 = Address::generate(&env);

    c.client.add_supported_token(&c.admin, &t1);
    c.client.add_supported_token(&c.admin, &t2);

    c.client.remove_supported_token(&c.admin, &t1);

    let list = c.client.get_supported_tokens();
    assert_eq!(list.len(), 2);
    assert!(list.iter().any(|t| t == t2));
    assert!(list.iter().all(|t| t != t1));
}

// ---------------------------------------------------------------------------
// remove_supported_token — authorization
// ---------------------------------------------------------------------------

/// A non-admin caller is rejected with `Unauthorized`.
#[test]
fn remove_supported_token_rejects_unauthorized_caller() {
    let env = Env::default();
    let c = ctx(&env);
    let extra = Address::generate(&env);
    let stranger = Address::generate(&env);

    c.client.add_supported_token(&c.admin, &extra);

    let result = c.client.try_remove_supported_token(&stranger, &extra);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

// ---------------------------------------------------------------------------
// remove_supported_token — invalid inputs
// ---------------------------------------------------------------------------

/// Attempting to remove the primary vault token is rejected with
/// `InvalidParameters`.
#[test]
fn remove_supported_token_rejects_primary_token() {
    let env = Env::default();
    let c = ctx(&env);

    let result = c
        .client
        .try_remove_supported_token(&c.admin, &c.primary_token);
    assert_eq!(result, Err(Ok(Error::InvalidParameters)));
}

/// Removing a token that was never added is rejected with `NotFound`.
#[test]
fn remove_supported_token_rejects_unknown_token() {
    let env = Env::default();
    let c = ctx(&env);
    let ghost = Address::generate(&env);

    let result = c.client.try_remove_supported_token(&c.admin, &ghost);
    assert_eq!(result, Err(Ok(Error::NotFound)));
}

// ---------------------------------------------------------------------------
// remove_supported_token — event
// ---------------------------------------------------------------------------

/// `remove_supported_token` emits a `token_removed` event with the correct
/// fields.
#[test]
fn remove_supported_token_emits_token_removed_event() {
    let env = Env::default();
    let c = ctx(&env);
    set_time(&env, 2_000_000);

    let extra = Address::generate(&env);
    c.client.add_supported_token(&c.admin, &extra);
    c.client.remove_supported_token(&c.admin, &extra);

    let events = env.events().all();
    let (_, topics, data) = events.last().unwrap().clone();

    let expected_topics: soroban_sdk::Vec<soroban_sdk::Val> =
        (TOPIC_TOKEN_REMOVED, extra.clone()).into_val(&env);
    let decoded: (Address, Address, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();

    assert_eq!(topics, expected_topics);
    assert_eq!(decoded.0, c.admin);
    assert_eq!(decoded.1, extra);
    assert_eq!(decoded.2, 2_000_000u64);
}

// ---------------------------------------------------------------------------
// get_supported_tokens — initial state
// ---------------------------------------------------------------------------

/// Before any extra token is added, only the primary token is returned.
#[test]
fn get_supported_tokens_returns_only_primary_before_any_addition() {
    let env = Env::default();
    let c = ctx(&env);

    let list = c.client.get_supported_tokens();
    assert_eq!(list.len(), 1);
    assert_eq!(list.get(0).unwrap(), c.primary_token);
}
