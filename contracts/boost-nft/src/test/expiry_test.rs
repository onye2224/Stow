//! Tests for boost NFT boost expiry (#778).

use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger as _},
    Address, Env,
};

use crate::{BoostNft, BoostNftClient, Error, Tier};

fn setup(env: &Env) -> (BoostNftClient, Address, u64) {
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_000);
    let id = env.register(BoostNft, ());
    let client = BoostNftClient::new(env, &id);
    let admin = Address::generate(env);
    client.initialize(&admin, &Address::generate(env));
    let token = client.mint(&admin, &Address::generate(env), &Tier::Gold, &1);
    (client, admin, token)
}

#[test]
fn set_boost_expiry_succeeds_for_admin() {
    let env = Env::default();
    let (c, admin, t) = setup(&env);
    c.set_boost_expiry(&admin, &t, &2_000);
    assert!(!c.check_boost_expiry(&t));
}

#[test]
fn set_boost_expiry_rejects_unauthorized() {
    let env = Env::default();
    let (c, _, t) = setup(&env);
    let stranger = Address::generate(&env);
    assert_eq!(
        c.try_set_boost_expiry(&stranger, &t, &2_000),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn set_boost_expiry_rejects_invalid_inputs() {
    let env = Env::default();
    let (c, admin, t) = setup(&env);
    assert_eq!(
        c.try_set_boost_expiry(&admin, &t, &1_000),
        Err(Ok(Error::InvalidExpiry))
    );
    assert_eq!(
        c.try_set_boost_expiry(&admin, &999, &2_000),
        Err(Ok(Error::NotFound))
    );
}

#[test]
fn check_boost_expiry_requires_expiry() {
    let env = Env::default();
    let (c, _, t) = setup(&env);
    assert_eq!(c.try_check_boost_expiry(&t), Err(Ok(Error::ExpiryNotSet)));
    assert_eq!(c.try_check_boost_expiry(&999), Err(Ok(Error::NotFound)));
}

#[test]
fn check_boost_expiry_reports_expired_after_time_passes() {
    let env = Env::default();
    let (c, admin, t) = setup(&env);
    c.set_boost_expiry(&admin, &t, &2_000);
    assert!(!c.check_boost_expiry(&t));
    env.ledger().with_mut(|l| l.timestamp = 2_000);
    assert!(c.check_boost_expiry(&t));
}

#[test]
fn boost_expiry_events_are_emitted() {
    let env = Env::default();
    let (c, admin, t) = setup(&env);
    c.set_boost_expiry(&admin, &t, &2_000);
    assert!(!env.events().all().is_empty());
    env.ledger().with_mut(|l| l.timestamp = 3_000);
    c.check_boost_expiry(&t);
    assert!(!env.events().all().is_empty());
}
