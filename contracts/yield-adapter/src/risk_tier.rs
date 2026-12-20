//! Strategy risk tiering (issue #768).
//!
//! The admin assigns each registered strategy a risk tier in
//! `1..=MAX_RISK_TIER` (1 = lowest risk). Tiers are stored separately from
//! `StrategyInfo` so existing strategy records are unchanged.

use soroban_sdk::{contracttype, Env, Symbol};

use crate::admin;
use crate::error::Error;
use crate::storage::extend_instance_ttl;
use crate::strategy;

/// Highest allowed risk tier.
pub const MAX_RISK_TIER: u32 = 5;

/// Topics `(Symbol("risk_tier_set"), strategy_id)` → data `(caller, tier, timestamp)`.
pub const TOPIC_RISK_TIER_SET: &str = "risk_tier_set";
/// Topics `(Symbol("risk_tier_queried"), strategy_id)` → data `(tier, timestamp)`.
pub const TOPIC_RISK_TIER_QUERIED: &str = "risk_tier_queried";

#[contracttype]
#[derive(Clone)]
pub enum RiskTierKey {
    /// Risk tier for a strategy id. Persistent; TTL bumped on read/write.
    Tier(u64),
}

fn bump(env: &Env, key: &RiskTierKey) {
    const DAY: u32 = 17_280;
    env.storage().persistent().extend_ttl(key, 29 * DAY, 30 * DAY);
}

/// Admin-only. Errors: `NotInitialized`, `Unauthorized`, `StrategyNotFound`,
/// `InvalidRiskTier`.
pub fn set_risk_tier(
    env: &Env,
    caller: soroban_sdk::Address,
    strategy_id: u64,
    tier: u32,
) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;
    strategy::get_strategy(env, strategy_id)?;
    if tier == 0 || tier > MAX_RISK_TIER {
        return Err(Error::InvalidRiskTier);
    }
    let key = RiskTierKey::Tier(strategy_id);
    env.storage().persistent().set(&key, &tier);
    bump(env, &key);
    env.events().publish(
        (Symbol::new(env, TOPIC_RISK_TIER_SET), strategy_id),
        (caller, tier, env.ledger().timestamp()),
    );
    Ok(())
}

/// Errors: `StrategyNotFound`.
pub fn get_risk_tier(env: &Env, strategy_id: u64) -> Result<u32, Error> {
    strategy::get_strategy(env, strategy_id)?;
    let key = RiskTierKey::Tier(strategy_id);
    let tier: u32 = env.storage().persistent().get(&key).unwrap_or(0);
    if tier != 0 {
        bump(env, &key);
    }
    env.events().publish(
        (Symbol::new(env, TOPIC_RISK_TIER_QUERIED), strategy_id),
        (tier, env.ledger().timestamp()),
    );
    Ok(tier)
}
