//! Tests for boost NFT transfer restrictions (#779).

use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger as _},
    Address, Env,
};

use crate::{BoostNft, BoostNftClient, Error, Tier};

fn setup(env: &Env) -> (BoostNftClient, Address, u64) {
    env.mock_all_auths();
    let id = env.register(BoostNft, ());
    let client = BoostNftClient::new(env, &id);
    let admin = Address::generate(env);
    client.initialize(&admin, &Address::generate(env));
    let token = client.mint(&admin, &Address::generate(env), &Tier::Silver, &1);
    (client, admin, token)
}

#[test]
fn set_restriction_succeeds_for_admin() {
    let env = Env::default();
    let (c, admin, t) = setup(&env);
    c.set_transfer_restriction(&admin, &t, &1_000);
    assert!(!c.check_transfer(&t));
}

#[test]
fn unrestricted_token_is_transferable() {
    let env = Env::default();
    let (c, _, t) = setup(&env);
    assert!(c.check_transfer(&t));
}

#[test]
fn restriction_expires() {
    let env = Env::default();
    let (c, admin, t) = setup(&env);
    c.set_transfer_restriction(&admin, &t, &1_000);
    env.ledger().set_timestamp(1_000);
    assert!(c.check_transfer(&t));
}

#[test]
fn set_restriction_rejects_unauthorized() {
    let env = Env::default();
    let (c, _, t) = setup(&env);
    let stranger = Address::generate(&env);
    assert_eq!(
        c.try_set_transfer_restriction(&stranger, &t, &1_000),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn set_restriction_rejects_invalid_inputs() {
    let env = Env::default();
    let (c, admin, t) = setup(&env);
    env.ledger().set_timestamp(500);
    assert_eq!(
        c.try_set_transfer_restriction(&admin, &t, &500),
        Err(Ok(Error::InvalidRestriction))
    );
    assert_eq!(
        c.try_set_transfer_restriction(&admin, &999, &1_000),
        Err(Ok(Error::NotFound))
    );
    assert_eq!(c.try_check_transfer(&999), Err(Ok(Error::NotFound)));
}

#[test]
fn restriction_events_are_emitted() {
    let env = Env::default();
    let (c, admin, t) = setup(&env);
    c.set_transfer_restriction(&admin, &t, &1_000);
    assert!(!env.events().all().is_empty());
    c.check_transfer(&t);
    assert!(!env.events().all().is_empty());
}
