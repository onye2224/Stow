//! Tests for strategy risk tiering (#768).

use soroban_sdk::testutils::{Address as _, Events as _};
use soroban_sdk::{Address, Env, IntoVal, Val};

use super::{register_mock_strategy, setup_with_token};
use crate::error::Error;
use crate::risk_tier::{TOPIC_RISK_TIER_QUERIED, TOPIC_RISK_TIER_SET};

#[test]
fn set_risk_tier_succeeds_for_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.set_risk_tier(&admin, &id, &3);
    assert_eq!(client.get_risk_tier(&id), 3);
}

#[test]
fn get_risk_tier_defaults_to_zero() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    assert_eq!(client.get_risk_tier(&id), 0);
}

#[test]
fn set_risk_tier_rejects_non_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_set_risk_tier(&stranger, &id, &2),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn set_risk_tier_rejects_invalid_tier() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    assert_eq!(
        client.try_set_risk_tier(&admin, &id, &0),
        Err(Ok(Error::InvalidRiskTier))
    );
    assert_eq!(
        client.try_set_risk_tier(&admin, &id, &6),
        Err(Ok(Error::InvalidRiskTier))
    );
}

#[test]
fn risk_tier_rejects_unknown_strategy() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, _tok) = setup_with_token(&env);
    assert_eq!(
        client.try_set_risk_tier(&admin, &99, &1),
        Err(Ok(Error::StrategyNotFound))
    );
    assert_eq!(
        client.try_get_risk_tier(&99),
        Err(Ok(Error::StrategyNotFound))
    );
}

#[test]
fn risk_tier_set_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.set_risk_tier(&admin, &id, &4);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_RISK_TIER_SET, id).into_val(&env);
    let decoded: (Address, u32, u64) =
        soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (admin, 4, now));
}

#[test]
fn risk_tier_queried_event_is_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _t, token) = setup_with_token(&env);
    let (_s, id) = register_mock_strategy(&env, &client, &admin, &token);
    client.set_risk_tier(&admin, &id, &2);
    client.get_risk_tier(&id);

    let now = env.ledger().timestamp();
    let (cid, topics, data) = env.events().all().last().unwrap().clone();
    let expected: soroban_sdk::Vec<Val> = (TOPIC_RISK_TIER_QUERIED, id).into_val(&env);
    let decoded: (u32, u64) = soroban_sdk::TryFromVal::try_from_val(&env, &data).unwrap();
    assert_eq!(cid, client.address);
    assert_eq!(topics, expected);
    assert_eq!(decoded, (2, now));
}
