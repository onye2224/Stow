//! Dust collection sweep tests (#704).

use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger, LedgerInfo},
    token::StellarAssetClient,
    Address, Env, IntoVal,
};

use crate::error::Error;
use crate::events::{TOPIC_DUST_SWEPT, TOPIC_DUST_THRESHOLD_SET};
use crate::{SavingsVault, SavingsVaultClient};

const UNIT: i128 = 10_000_000; // 1 token (7 decimals)

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

struct Ctx<'a> {
    env: &'a Env,
    client: SavingsVaultClient<'a>,
    admin: Address,
    token: Address,
}

fn ctx(env: &Env) -> Ctx<'_> {
    env.mock_all_auths();
    let client = SavingsVaultClient::new(env, &env.register(SavingsVault, ()));
    let admin = Address::generate(env);
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(env))
        .address();
    client.initialize(&admin, &token);
    Ctx { env, client, admin, token }
}

fn mint(env: &Env, token: &Address, recipient: &Address, amount: i128) {
    StellarAssetClient::new(env, token).mint(recipient, &amount);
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

/// Create an owner with a deposited flexible account of `amount`.
fn deposited_owner(c: &Ctx, amount: i128) -> Address {
    let owner = Address::generate(c.env);
    mint(c.env, &c.token, &owner, amount);
    c.client.deposit(&owner, &amount);
    owner
}

// ---------------------------------------------------------------------------
// set_dust_threshold — success
// ---------------------------------------------------------------------------

/// Admin can configure the dust threshold; `dust_config` reflects it.
#[test]
fn set_dust_threshold_stores_config() {
    let env = Env::default();
    let c = ctx(&env);
    let recipient = Address::generate(&env);

    c.client
        .set_dust_threshold(&c.admin, &(5 * UNIT), &recipient);

    let cfg = c.client.dust_config().expect("config must be set");
    assert_eq!(cfg.threshold, 5 * UNIT);
    assert_eq!(cfg.recipient, recipient);
}

/// A second call to `set_dust_threshold` overwrites the previous values.
#[test]
fn set_dust_threshold_overwrites_previous_config() {
    let env = Env::default();
    let c = ctx(&env);
    let r1 = Address::generate(&env);
    let r2 = Address::generate(&env);

    c.client.set_dust_threshold(&c.admin, &(2 * UNIT), &r1);
    c.client.set_dust_threshold(&c.admin, &(10 * UNIT), &r2);

    let cfg = c.client.dust_config().expect("config must be set");
    assert_eq!(cfg.threshold, 10 * UNIT);
    assert_eq!(cfg.recipient, r2);
}

// ---------------------------------------------------------------------------
// set_dust_threshold — authorization & validation errors
// ---------------------------------------------------------------------------

/// A non-admin caller is rejected with `Unauthorized`.
#[test]
fn set_dust_threshold_rejects_unauthorized_caller() {
    let env = Env::default();
    let c = ctx(&env);
    let stranger = Address::generate(&env);
    let recipient = Address::generate(&env);

    let result = c
        .client
        .try_set_dust_threshold(&stranger, &(1 * UNIT), &recipient);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

/// A threshold of 0 is rejected with `InvalidParameters`.
#[test]
fn set_dust_threshold_rejects_zero_threshold() {
    let env = Env::default();
    let c = ctx(&env);
    let recipient = Address::generate(&env);

    let result = c
        .client
        .try_set_dust_threshold(&c.admin, &0i128, &recipient);
    assert_eq!(result, Err(Ok(Error::InvalidParameters)));
}

/// A negative threshold is rejected with `InvalidParameters`.
#[test]
fn set_dust_threshold_rejects_negative_threshold() {
    let env = Env::default();
    let c = ctx(&env);
    let recipient = Address::generate(&env);

    let result = c
        .client
        .try_set_dust_threshold(&c.admin, &(-1i128), &recipient);
    assert_eq!(result, Err(Ok(Error::InvalidParameters)));
}

// ---------------------------------------------------------------------------
// set_dust_threshold — event
// ---------------------------------------------------------------------------

/// `set_dust_threshold` emits a `dust_threshold_set` event with the correct
/// fields.
#[test]
fn set_dust_threshold_emits_event() {
    let env = Env::default();
    let c = ctx(&env);
    set_time(&env, 1_000_000);

    let threshold = 3 * UNIT;
    let recipient = Address::generate(&env);
    c.client
        .set_dust_threshold(&c.admin, &threshold, &recipient);

    let events = env.events().all();
    let (_, topics, data) = events.last().unwrap().clone();

    let expected_topics: soroban_sdk::Vec<soroban_sdk::Val> =
        (TOPIC_DUST_THRESHOLD_SET,).into_val(&env);
    let decoded: (Address, i128, Address, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();

    assert_eq!(topics, expected_topics);
    assert_eq!(decoded.0, c.admin);
    assert_eq!(decoded.1, threshold);
    assert_eq!(decoded.2, recipient);
    assert_eq!(decoded.3, 1_000_000u64);
}

// ---------------------------------------------------------------------------
// sweep_dust — success
// ---------------------------------------------------------------------------

/// `sweep_dust` transfers the entire balance to the recipient and returns
/// the swept amount.
#[test]
fn sweep_dust_transfers_full_balance_to_recipient() {
    let env = Env::default();
    let c = ctx(&env);
    let recipient = Address::generate(&env);

    c.client
        .set_dust_threshold(&c.admin, &(5 * UNIT), &recipient);

    let owner = deposited_owner(&c, 3 * UNIT); // 3 < threshold 5
    let swept = c.client.sweep_dust(&owner);

    assert_eq!(swept, 3 * UNIT);
    // Owner's account balance is now zero.
    assert_eq!(c.client.get_account(&owner).balance, 0);
}

/// An account whose balance equals the threshold is accepted as dust.
#[test]
fn sweep_dust_accepts_balance_equal_to_threshold() {
    let env = Env::default();
    let c = ctx(&env);
    let recipient = Address::generate(&env);

    c.client
        .set_dust_threshold(&c.admin, &(5 * UNIT), &recipient);

    let owner = deposited_owner(&c, 5 * UNIT); // exactly at threshold
    let swept = c.client.sweep_dust(&owner);

    assert_eq!(swept, 5 * UNIT);
    assert_eq!(c.client.get_account(&owner).balance, 0);
}

/// The minimum non-zero balance (1 stroop) qualifies as dust.
#[test]
fn sweep_dust_accepts_minimum_balance() {
    let env = Env::default();
    let c = ctx(&env);
    let recipient = Address::generate(&env);

    c.client
        .set_dust_threshold(&c.admin, &(UNIT), &recipient);

    let owner = deposited_owner(&c, 1); // 1 stroop
    let swept = c.client.sweep_dust(&owner);

    assert_eq!(swept, 1);
    assert_eq!(c.client.get_account(&owner).balance, 0);
}

// ---------------------------------------------------------------------------
// sweep_dust — error cases
// ---------------------------------------------------------------------------

/// `sweep_dust` fails with `DustThresholdNotSet` before
/// `set_dust_threshold` has been called.
#[test]
fn sweep_dust_fails_when_threshold_not_configured() {
    let env = Env::default();
    let c = ctx(&env);

    let owner = deposited_owner(&c, 1 * UNIT);
    let result = c.client.try_sweep_dust(&owner);
    assert_eq!(result, Err(Ok(Error::DustThresholdNotSet)));
}

/// `sweep_dust` fails with `NotFound` for an owner with no flexible account.
#[test]
fn sweep_dust_fails_for_unknown_owner() {
    let env = Env::default();
    let c = ctx(&env);
    let recipient = Address::generate(&env);
    c.client
        .set_dust_threshold(&c.admin, &(5 * UNIT), &recipient);

    let stranger = Address::generate(&env);
    let result = c.client.try_sweep_dust(&stranger);
    assert_eq!(result, Err(Ok(Error::NotFound)));
}

/// `sweep_dust` fails with `InsufficientBalance` when the account balance
/// is zero.
#[test]
fn sweep_dust_fails_for_zero_balance() {
    let env = Env::default();
    let c = ctx(&env);
    let recipient = Address::generate(&env);
    c.client
        .set_dust_threshold(&c.admin, &(5 * UNIT), &recipient);

    // Create an account then drain it.
    let owner = Address::generate(&env);
    mint(&env, &c.token, &owner, 2 * UNIT);
    c.client.deposit(&owner, &(2 * UNIT));
    c.client.withdraw(&owner, &(2 * UNIT));

    let result = c.client.try_sweep_dust(&owner);
    assert_eq!(result, Err(Ok(Error::InsufficientBalance)));
}

/// `sweep_dust` fails with `BalanceAboveDustThreshold` when the balance
/// exceeds the threshold.
#[test]
fn sweep_dust_fails_when_balance_exceeds_threshold() {
    let env = Env::default();
    let c = ctx(&env);
    let recipient = Address::generate(&env);

    c.client
        .set_dust_threshold(&c.admin, &(5 * UNIT), &recipient);

    let owner = deposited_owner(&c, 6 * UNIT); // 6 > threshold 5
    let result = c.client.try_sweep_dust(&owner);
    assert_eq!(result, Err(Ok(Error::BalanceAboveDustThreshold)));
}

// ---------------------------------------------------------------------------
// sweep_dust — event
// ---------------------------------------------------------------------------

/// `sweep_dust` emits a `dust_swept` event with the correct fields.
#[test]
fn sweep_dust_emits_dust_swept_event() {
    let env = Env::default();
    let c = ctx(&env);
    set_time(&env, 2_000_000);

    let recipient = Address::generate(&env);
    c.client
        .set_dust_threshold(&c.admin, &(10 * UNIT), &recipient);

    let owner = deposited_owner(&c, 4 * UNIT);
    c.client.sweep_dust(&owner);

    let events = env.events().all();
    let (_, topics, data) = events.last().unwrap().clone();

    let expected_topics: soroban_sdk::Vec<soroban_sdk::Val> =
        (TOPIC_DUST_SWEPT, owner.clone()).into_val(&env);
    let decoded: (Address, i128, Address, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();

    assert_eq!(topics, expected_topics);
    assert_eq!(decoded.0, owner);
    assert_eq!(decoded.1, 4 * UNIT);
    assert_eq!(decoded.2, recipient);
    assert_eq!(decoded.3, 2_000_000u64);
}

// ---------------------------------------------------------------------------
// dust_config — initial state
// ---------------------------------------------------------------------------

/// Before `set_dust_threshold` is called, `dust_config` returns `None`.
#[test]
fn dust_config_returns_none_before_configuration() {
    let env = Env::default();
    let c = ctx(&env);

    assert!(c.client.dust_config().is_none());
}
