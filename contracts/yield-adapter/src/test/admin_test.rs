//! Tests for adapter admin controls (#773): `set_admin` / `transfer_admin`.

use soroban_sdk::testutils::{Address as _, Events as _};
use soroban_sdk::{Address, Env, IntoVal, Val};

use super::setup_with_token;
use crate::error::Error;
use crate::events::{TOPIC_ADMIN_SET, TOPIC_ADMIN_TRANSFERRED};

#[test]
fn set_admin_succeeds_for_current_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, _t, _tok) = setup_with_token(&env);
    let new_admin = Address::generate(&env);
    client.set_admin(&new_admin);
    assert_eq!(client.admin(), new_admin);
}

#[test]
fn transfer_admin_applies_new_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let new_admin = Address::generate(&env);
    client.transfer_admin(&admin, &new_admin);
    assert_eq!(client.admin(), new_admin);
}

#[test]
fn transfer_admin_rejects_non_admin_caller() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let stranger = Address::generate(&env);
    let result = client.try_transfer_admin(&stranger, &stranger);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
    assert_eq!(client.admin(), admin);
}

#[test]
fn transfer_admin_rejects_current_admin_as_target() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let result = client.try_transfer_admin(&admin, &admin);
    assert_eq!(result, Err(Ok(Error::InvalidAdmin)));
}

#[test]
fn transfer_admin_old_admin_loses_access() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let new_admin = Address::generate(&env);
    client.transfer_admin(&admin, &new_admin);
    let result = client.try_transfer_admin(&admin, &admin);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

#[test]
fn admin_set_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let new_admin = Address::generate(&env);
    client.set_admin(&new_admin);

    let now = env.ledger().timestamp();
    let (id, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_ADMIN_SET,).into_val(&env);
    let decoded: (Address, Address, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(id, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, new_admin, now));
}

#[test]
fn admin_transferred_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    let new_admin = Address::generate(&env);
    client.transfer_admin(&admin, &new_admin);

    let now = env.ledger().timestamp();
    let (id, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_ADMIN_TRANSFERRED,).into_val(&env);
    let decoded: (Address, Address, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(id, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, new_admin, now));
}
