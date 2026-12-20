//! Withdrawal address whitelist tests.
//!
//! Tests cover: admin adds an address, unauthorized callers are rejected,
//! removal applies the expected whitelist state, invalid inputs (duplicate,
//! over-capacity, removing an absent entry) are rejected with clear errors,
//! and the `WithdrawAddressAdded` / `WithdrawAddressRemoved` events fire.

use soroban_sdk::{
    testutils::{Address as _, Events as _},
    Address, Env, TryFromVal, Val,
};

extern crate std;
use std::string::ToString;

use crate::error::Error;
use crate::events::{TOPIC_WITHDRAW_ADDRESS_ADDED, TOPIC_WITHDRAW_ADDRESS_REMOVED};
use crate::withdraw_whitelist::MAX_WHITELIST_SIZE;
use crate::{SavingsVault, SavingsVaultClient};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

struct Ctx<'a> {
    client: SavingsVaultClient<'a>,
    admin: Address,
}

fn ctx(env: &Env) -> Ctx<'_> {
    env.mock_all_auths();
    let client = SavingsVaultClient::new(env, &env.register(SavingsVault, ()));
    let admin = Address::generate(env);
    let token_admin = Address::generate(env);
    let token = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    client.initialize(&admin, &token);
    Ctx { client, admin }
}

/// Soroban 22 events are `(Address, Vec<Val>, Val)` tuples; match the first
/// topic element against a string name.
fn topic_matches(env: &Env, topics: &soroban_sdk::Vec<Val>, name: &str) -> bool {
    if let Some(first) = topics.get(0) {
        if let Ok(s) = soroban_sdk::String::try_from_val(env, &first) {
            return s.to_string() == name;
        }
        if let Ok(sym) = soroban_sdk::Symbol::try_from_val(env, &first) {
            return sym.to_string() == name;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Add
// ---------------------------------------------------------------------------

#[test]
fn add_withdraw_address_succeeds_for_admin() {
    let env = Env::default();
    let c = ctx(&env);
    let addr = Address::generate(&env);

    c.client.add_withdraw_address(&c.admin, &addr);

    assert!(c.client.is_withdraw_whitelisted(&addr));
    let list = c.client.withdraw_whitelist();
    assert_eq!(list.len(), 1);
    assert_eq!(list.get(0).unwrap(), addr);
}

#[test]
fn add_multiple_addresses_accumulates() {
    let env = Env::default();
    let c = ctx(&env);
    let a = Address::generate(&env);
    let b = Address::generate(&env);

    c.client.add_withdraw_address(&c.admin, &a);
    c.client.add_withdraw_address(&c.admin, &b);

    assert_eq!(c.client.withdraw_whitelist().len(), 2);
    assert!(c.client.is_withdraw_whitelisted(&a));
    assert!(c.client.is_withdraw_whitelisted(&b));
}

#[test]
fn non_admin_cannot_add_withdraw_address() {
    let env = Env::default();
    let c = ctx(&env);
    let attacker = Address::generate(&env);
    let addr = Address::generate(&env);

    assert_eq!(
        c.client.try_add_withdraw_address(&attacker, &addr),
        Err(Ok(Error::Unauthorized))
    );
    assert!(!c.client.is_withdraw_whitelisted(&addr));
}

#[test]
fn non_admin_cannot_remove_withdraw_address() {
    let env = Env::default();
    let c = ctx(&env);
    let attacker = Address::generate(&env);
    let addr = Address::generate(&env);
    c.client.add_withdraw_address(&c.admin, &addr);

    assert_eq!(
        c.client.try_remove_withdraw_address(&attacker, &addr),
        Err(Ok(Error::Unauthorized))
    );
    // Still whitelisted — the unauthorized call did not mutate state.
    assert!(c.client.is_withdraw_whitelisted(&addr));
}

// ---------------------------------------------------------------------------
// Invalid inputs
// ---------------------------------------------------------------------------

#[test]
fn adding_duplicate_rejected() {
    let env = Env::default();
    let c = ctx(&env);
    let addr = Address::generate(&env);

    c.client.add_withdraw_address(&c.admin, &addr);
    assert_eq!(
        c.client.try_add_withdraw_address(&c.admin, &addr),
        Err(Ok(Error::WhitelistEntryExists))
    );
    assert_eq!(c.client.withdraw_whitelist().len(), 1);
}

#[test]
fn adding_beyond_capacity_rejected() {
    let env = Env::default();
    let c = ctx(&env);

    // Fill the whitelist to its maximum.
    for _ in 0..MAX_WHITELIST_SIZE {
        c.client.add_withdraw_address(&c.admin, &Address::generate(&env));
    }
    assert_eq!(c.client.withdraw_whitelist().len(), MAX_WHITELIST_SIZE);

    // One more must be rejected.
    assert_eq!(
        c.client
            .try_add_withdraw_address(&c.admin, &Address::generate(&env)),
        Err(Ok(Error::WhitelistFull))
    );
}

#[test]
fn removing_absent_address_rejected() {
    let env = Env::default();
    let c = ctx(&env);
    let addr = Address::generate(&env);

    assert_eq!(
        c.client.try_remove_withdraw_address(&c.admin, &addr),
        Err(Ok(Error::NotFound))
    );
}

// ---------------------------------------------------------------------------
// Remove applies expected state
// ---------------------------------------------------------------------------

#[test]
fn remove_withdraw_address_applies_expected_state() {
    let env = Env::default();
    let c = ctx(&env);
    let a = Address::generate(&env);
    let b = Address::generate(&env);
    let d = Address::generate(&env);

    c.client.add_withdraw_address(&c.admin, &a);
    c.client.add_withdraw_address(&c.admin, &b);
    c.client.add_withdraw_address(&c.admin, &d);
    assert_eq!(c.client.withdraw_whitelist().len(), 3);

    c.client.remove_withdraw_address(&c.admin, &b);

    let list = c.client.withdraw_whitelist();
    assert_eq!(list.len(), 2);
    assert!(c.client.is_withdraw_whitelisted(&a));
    assert!(!c.client.is_withdraw_whitelisted(&b));
    assert!(c.client.is_withdraw_whitelisted(&d));

    // Removing the last remaining entries empties the whitelist.
    c.client.remove_withdraw_address(&c.admin, &a);
    c.client.remove_withdraw_address(&c.admin, &d);
    assert_eq!(c.client.withdraw_whitelist().len(), 0);
}

#[test]
fn readding_after_removal_succeeds() {
    let env = Env::default();
    let c = ctx(&env);
    let addr = Address::generate(&env);

    c.client.add_withdraw_address(&c.admin, &addr);
    c.client.remove_withdraw_address(&c.admin, &addr);
    // Re-adding is allowed once it has been removed.
    c.client.add_withdraw_address(&c.admin, &addr);
    assert!(c.client.is_withdraw_whitelisted(&addr));
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

#[test]
fn withdraw_address_added_event_emitted() {
    let env = Env::default();
    let c = ctx(&env);
    let addr = Address::generate(&env);

    c.client.add_withdraw_address(&c.admin, &addr);

    let events = env.events().all();
    let found = events
        .iter()
        .any(|(_contract, topics, _data)| topic_matches(&env, &topics, TOPIC_WITHDRAW_ADDRESS_ADDED));
    assert!(found, "WithdrawAddressAdded event must be emitted");
}

#[test]
fn withdraw_address_removed_event_emitted() {
    let env = Env::default();
    let c = ctx(&env);
    let addr = Address::generate(&env);
    c.client.add_withdraw_address(&c.admin, &addr);

    c.client.remove_withdraw_address(&c.admin, &addr);

    let events = env.events().all();
    let found = events.iter().any(|(_contract, topics, _data)| {
        topic_matches(&env, &topics, TOPIC_WITHDRAW_ADDRESS_REMOVED)
    });
    assert!(found, "WithdrawAddressRemoved event must be emitted");
}
