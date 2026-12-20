//! Tests for boost NFT mint cap (#783).

use soroban_sdk::{
    testutils::{Address as _, Events as _},
    Address, Env,
};

use crate::{BoostNft, BoostNftClient, Error, Tier};

fn setup(env: &Env) -> (BoostNftClient, Address) {
    env.mock_all_auths();
    let id = env.register(BoostNft, ());
    let client = BoostNftClient::new(env, &id);
    let admin = Address::generate(env);
    client.initialize(&admin, &Address::generate(env));
    (client, admin)
}

#[test]
fn set_mint_cap_succeeds_for_admin() {
    let env = Env::default();
    let (c, admin) = setup(&env);
    c.set_mint_cap(&admin, &5);
    assert!(!c.check_mint_cap());
}

#[test]
fn set_mint_cap_rejects_unauthorized() {
    let env = Env::default();
    let (c, _) = setup(&env);
    let stranger = Address::generate(&env);
    assert_eq!(c.try_set_mint_cap(&stranger, &5), Err(Ok(Error::Unauthorized)));
}

#[test]
fn set_mint_cap_rejects_invalid_values() {
    let env = Env::default();
    let (c, admin) = setup(&env);
    assert_eq!(c.try_set_mint_cap(&admin, &0), Err(Ok(Error::InvalidMintCap)));
    let to = Address::generate(&env);
    c.mint(&admin, &to, &Tier::Bronze, &1);
    c.mint(&admin, &to, &Tier::Bronze, &1);
    assert_eq!(c.try_set_mint_cap(&admin, &1), Err(Ok(Error::InvalidMintCap)));
}

#[test]
fn check_mint_cap_requires_cap() {
    let env = Env::default();
    let (c, _) = setup(&env);
    assert_eq!(c.try_check_mint_cap(), Err(Ok(Error::MintCapNotSet)));
}

#[test]
fn check_mint_cap_reports_reached() {
    let env = Env::default();
    let (c, admin) = setup(&env);
    c.set_mint_cap(&admin, &1);
    assert!(!c.check_mint_cap());
    c.mint(&admin, &Address::generate(&env), &Tier::Gold, &1);
    assert!(c.check_mint_cap());
}

#[test]
fn mint_cap_events_are_emitted() {
    let env = Env::default();
    let (c, admin) = setup(&env);
    c.set_mint_cap(&admin, &1);
    assert!(!env.events().all().is_empty());
    c.mint(&admin, &Address::generate(&env), &Tier::Gold, &1);
    c.check_mint_cap();
    assert!(!env.events().all().is_empty());
}
