//! Tests for boost NFT rarity levels (#790).

use soroban_sdk::{
    testutils::{Address as _, Events as _},
    Address, Env,
};

use crate::{rarity::MAX_RARITY, BoostNft, BoostNftClient, Error, Tier};

fn setup(env: &Env) -> (BoostNftClient, Address, Address, u64) {
    env.mock_all_auths();
    let id = env.register(BoostNft, ());
    let client = BoostNftClient::new(env, &id);
    let admin = Address::generate(env);
    let minter = Address::generate(env);
    client.initialize(&admin, &minter);
    let to = Address::generate(env);
    let token = client.mint(&admin, &to, &Tier::Bronze, &100);
    (client, admin, minter, token)
}

#[test]
fn set_rarity_succeeds_for_admin_and_minter() {
    let env = Env::default();
    let (c, admin, minter, t) = setup(&env);
    c.set_rarity(&admin, &t, &2);
    assert_eq!(c.get_rarity(&t), 2);
    c.set_rarity(&minter, &t, &MAX_RARITY);
    assert_eq!(c.get_rarity(&t), MAX_RARITY);
}

#[test]
fn default_rarity_is_zero() {
    let env = Env::default();
    let (c, _, _, t) = setup(&env);
    assert_eq!(c.get_rarity(&t), 0);
}

#[test]
fn set_rarity_rejects_unauthorized() {
    let env = Env::default();
    let (c, _, _, t) = setup(&env);
    let stranger = Address::generate(&env);
    assert_eq!(
        c.try_set_rarity(&stranger, &t, &1),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn set_rarity_rejects_invalid_level() {
    let env = Env::default();
    let (c, admin, _, t) = setup(&env);
    assert_eq!(
        c.try_set_rarity(&admin, &t, &(MAX_RARITY + 1)),
        Err(Ok(Error::InvalidRarity))
    );
}

#[test]
fn rarity_rejects_unknown_token() {
    let env = Env::default();
    let (c, admin, _, _) = setup(&env);
    assert_eq!(c.try_set_rarity(&admin, &999, &1), Err(Ok(Error::NotFound)));
    assert_eq!(c.try_get_rarity(&999), Err(Ok(Error::NotFound)));
}

#[test]
fn rarity_events_are_emitted() {
    let env = Env::default();
    let (c, admin, _, t) = setup(&env);
    c.set_rarity(&admin, &t, &3);
    assert!(!env.events().all().is_empty());
    c.get_rarity(&t);
    assert!(!env.events().all().is_empty());
}
