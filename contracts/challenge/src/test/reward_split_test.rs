//! Reward pool split tests (#716).
//!
//! Covers: configuration by the creator only, the share invariants (sum,
//! duplicates, lengths, cap), persisted split state, settlement reserving the
//! pool while a split is in force, distribution paying each recipient its
//! floor share with the rounding remainder on the last recipient, the
//! drained-pool bookkeeping, and the `SplitConfigured` /
//! `RewardsDistributed` event payloads.

extern crate std;

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{token, vec, Address, Env, Symbol, TryFromVal, Val};

use crate::{
    ChallengeConfig, ChallengeContract, ChallengeContractClient, ChallengeKind, ChallengeStatus,
    Error,
};

const DAY: u64 = 86_400;
const START: u64 = 1_000_000;
const STAKE: i128 = 1_000;

struct Ctx<'a> {
    env: Env,
    client: ChallengeContractClient<'a>,
    token: Address,
}

fn setup<'a>() -> Ctx<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = START);
    let client = ChallengeContractClient::new(&env, &env.register(ChallengeContract, ()));
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    Ctx { env, client, token }
}

impl Ctx<'_> {
    fn config(&self) -> ChallengeConfig {
        ChallengeConfig {
            token: self.token.clone(),
            kind: ChallengeKind::TotalSaved,
            target: 5_000,
            entry_fee: STAKE,
            penalty_bps: 2_000, // 20%
            deadline: START + 7 * DAY,
            period: DAY,
            min_participants: 2,
            max_participants: 10,
        }
    }

    fn create(&self, config: &ChallengeConfig) -> u64 {
        self.client
            .create_challenge(&Address::generate(&self.env), config)
    }

    fn funded(&self, amount: i128) -> Address {
        let who = Address::generate(&self.env);
        token::StellarAssetClient::new(&self.env, &self.token).mint(&who, &amount);
        who
    }

    fn joined(&self, id: u64, funds: i128) -> Address {
        let who = self.funded(funds);
        self.client.join(&who, &id);
        who
    }

    fn balance(&self, who: &Address) -> i128 {
        token::Client::new(&self.env, &self.token).balance(who)
    }

    fn end(&self, id: u64) {
        let deadline = self.client.get_challenge(&id).config.deadline;
        self.env.ledger().with_mut(|l| l.timestamp = deadline);
    }

    /// Whether the last invocation emitted an event whose first topic is
    /// `name`, paired with the given challenge id.
    fn emitted(&self, name: &str, id: u64) -> bool {
        let topic = Symbol::new(&self.env, name);
        self.env.events().all().iter().any(|(contract, topics, _)| {
            contract == self.client.address
                && topics.len() == 2
                && topics
                    .get(0)
                    .and_then(|v| Symbol::try_from_val(&self.env, &v).ok())
                    == Some(topic.clone())
                && topics
                    .get(1)
                    .and_then(|v| u64::try_from_val(&self.env, &v).ok())
                    == Some(id)
        })
    }

    /// Data tuple of the `name` event: first field decoded as i128 (it is
    /// the challenge id, a `u64`, of both split events).
    fn data_head(&self, name: &str) -> Option<i128> {
        let topic = Symbol::new(&self.env, name);
        self.env
            .events()
            .all()
            .iter()
            .find_map(|(contract, topics, data)| {
                if contract != self.client.address
                    || topics
                        .get(0)
                        .and_then(|v| Symbol::try_from_val(&self.env, &v).ok())
                        != Some(topic.clone())
                {
                    return None;
                }
                let vals: soroban_sdk::Vec<Val> =
                    soroban_sdk::Vec::try_from_val(&self.env, &data).ok()?;
                vals.get(0)
                    .and_then(|v| u64::try_from_val(&self.env, &v).ok())
                    .map(i128::from)
            })
    }
}

// ── Configuration ──────────────────────────────────────────────────────────

#[test]
fn creator_configures_a_split_that_is_stored_and_emitted() {
    let c = setup();
    let config = c.config();
    let creator = Address::generate(&c.env);
    let id = c.client.create_challenge(&creator, &config);
    let a = Address::generate(&c.env);
    let b = Address::generate(&c.env);

    c.client.configure_split(
        &creator,
        &id,
        &vec![&c.env, a.clone(), b.clone()],
        &vec![&c.env, 6_000u32, 4_000u32],
    );
    assert!(c.emitted("SplitConfigured", id));
    assert_eq!(c.data_head("SplitConfigured"), Some(1));

    let split = c.client.get_reward_split(&id).unwrap();
    assert_eq!(split.challenge_id, id);
    assert_eq!(split.recipients, vec![&c.env, a.clone(), b.clone()]);
    assert_eq!(split.shares_bps, vec![&c.env, 6_000u32, 4_000u32]);
    assert_eq!(split.configured_at, START);
    assert!(!split.distributed);
    assert_eq!(split.distributed_at, 0);
    assert_eq!(split.total_paid, 0);

    // A second challenge carries no split state of its own.
    let id2 = c.client.create_challenge(&creator, &config);
    assert!(c.client.get_reward_split(&id2).is_none());
}

#[test]
fn only_the_creator_may_configure_a_split() {
    let c = setup();
    let id = c.create(&c.config());
    let creator = c.client.get_challenge(&id).creator;
    let recipients = vec![&c.env, Address::generate(&c.env)];
    let shares = vec![&c.env, 10_000u32];

    let stranger = Address::generate(&c.env);
    assert_eq!(
        c.client
            .try_configure_split(&stranger, &id, &recipients, &shares),
        Err(Ok(Error::Unauthorized))
    );
    assert!(c.client.get_reward_split(&id).is_none());

    c.client
        .configure_split(&creator, &id, &recipients, &shares);
    assert!(c.client.get_reward_split(&id).is_some());
}

#[test]
fn malformed_share_lists_are_rejected() {
    let c = setup();
    let id = c.create(&c.config());
    let creator = c.client.get_challenge(&id).creator;
    let a = Address::generate(&c.env);
    let b = Address::generate(&c.env);

    let try_configure = |recipients: &soroban_sdk::Vec<Address>, shares: &soroban_sdk::Vec<u32>| {
        c.client
            .try_configure_split(&creator, &id, recipients, shares)
    };

    // Empty lists.
    assert_eq!(
        try_configure(&vec![&c.env], &vec![&c.env]),
        Err(Ok(Error::InvalidSplit))
    );
    // Parallel-length mismatch.
    assert_eq!(
        try_configure(&vec![&c.env, a.clone(), b.clone()], &vec![&c.env, 5_000u32]),
        Err(Ok(Error::InvalidSplit))
    );
    // Shares not summing to 10 000.
    assert_eq!(
        try_configure(
            &vec![&c.env, a.clone(), b.clone()],
            &vec![&c.env, 5_000u32, 4_000u32]
        ),
        Err(Ok(Error::InvalidSplit))
    );
    // A zero share.
    assert_eq!(
        try_configure(
            &vec![&c.env, a.clone(), b.clone()],
            &vec![&c.env, 10_000u32, 0u32]
        ),
        Err(Ok(Error::InvalidSplit))
    );
    // A duplicate recipient.
    assert_eq!(
        try_configure(
            &vec![&c.env, a.clone(), a.clone()],
            &vec![&c.env, 5_000u32, 5_000u32]
        ),
        Err(Ok(Error::InvalidSplit))
    );
    // More recipients than the cap.
    let mut many: soroban_sdk::Vec<Address> = soroban_sdk::Vec::new(&c.env);
    let mut shares: soroban_sdk::Vec<u32> = soroban_sdk::Vec::new(&c.env);
    let even = 10_000 / (crate::MAX_SPLIT_RECIPIENTS + 1);
    for i in 0..=crate::MAX_SPLIT_RECIPIENTS {
        many.push_back(Address::generate(&c.env));
        // The last share absorbs the rounding so the sum stays 10 000.
        shares.push_back(if i == crate::MAX_SPLIT_RECIPIENTS {
            10_000 - even * crate::MAX_SPLIT_RECIPIENTS
        } else {
            even
        });
    }
    assert_eq!(try_configure(&many, &shares), Err(Ok(Error::InvalidSplit)));

    // Unknown challenge.
    assert_eq!(
        c.client.try_configure_split(
            &creator,
            &99,
            &vec![&c.env, a.clone(), b.clone()],
            &vec![&c.env, 5_000u32, 5_000u32]
        ),
        Err(Ok(Error::NotFound))
    );
    // Nothing above was persisted.
    assert!(c.client.get_reward_split(&id).is_none());
}

#[test]
fn split_can_be_reconfigured_until_distributed() {
    let c = setup();
    let id = c.create(&c.config());
    let creator = c.client.get_challenge(&id).creator;
    let a = Address::generate(&c.env);
    let b = Address::generate(&c.env);

    c.client.configure_split(
        &creator,
        &id,
        &vec![&c.env, a.clone()],
        &vec![&c.env, 10_000u32],
    );
    c.client.configure_split(
        &creator,
        &id,
        &vec![&c.env, a.clone(), b.clone()],
        &vec![&c.env, 7_000u32, 3_000u32],
    );
    let split = c.client.get_reward_split(&id).unwrap();
    assert_eq!(split.recipients.len(), 2);
    assert_eq!(split.shares_bps, vec![&c.env, 7_000u32, 3_000u32]);
    assert!(!split.distributed);
}

// ── Distribution ───────────────────────────────────────────────────────────

#[test]
fn distribution_pays_the_pool_to_the_split_recipients() {
    let c = setup();
    let id = c.create(&c.config());
    let winner = c.joined(id, 10_000);
    let loser = c.joined(id, 10_000);
    c.client.deposit(&winner, &id, &5_000);
    c.client.deposit(&loser, &id, &1_000);

    let creator = c.client.get_challenge(&id).creator;
    let sponsor = Address::generate(&c.env);
    let treasury = Address::generate(&c.env);
    c.client.configure_split(
        &creator,
        &id,
        &vec![&c.env, sponsor.clone(), treasury.clone()],
        &vec![&c.env, 6_000u32, 4_000u32],
    );

    // Too early: the pool is not fixed yet.
    assert_eq!(
        c.client
            .try_distribute_rewards(&Address::generate(&c.env), &id),
        Err(Ok(Error::ChallengeNotEnded))
    );
    c.end(id);

    let paid = c.client.distribute_rewards(&Address::generate(&c.env), &id);
    assert!(c.emitted("RewardsDistributed", id));
    assert_eq!(c.data_head("RewardsDistributed"), Some(1));
    // The loser's 20% penalty (200) forms the pool: 120 / 80.
    assert_eq!(paid, 200);
    assert_eq!(c.balance(&sponsor), 120);
    assert_eq!(c.balance(&treasury), 80);

    // The split state records the completed distribution.
    let split = c.client.get_reward_split(&id).unwrap();
    assert!(split.distributed);
    assert_eq!(split.distributed_at, START + 7 * DAY);
    assert_eq!(split.total_paid, 200);

    // The pool is fully drained on the challenge too.
    let challenge = c.client.get_challenge(&id);
    assert_eq!(challenge.prize_pool, 200);
    assert_eq!(challenge.prize_paid, 200);

    // Settling after distribution still returns stakes and savings — but
    // no prize share, since the pool went to the split recipients.
    assert_eq!(c.client.settle(&id, &loser), STAKE - 200 + 1_000);
    assert_eq!(c.client.settle(&id, &winner), STAKE + 5_000);
    assert_eq!(c.client.get_challenge(&id).status, ChallengeStatus::Closed);
    assert_eq!(c.balance(&c.client.address), 0);

    // Distributing twice is rejected, and so is reconfiguring afterwards
    // (the pool is gone either way).
    assert_eq!(
        c.client
            .try_distribute_rewards(&Address::generate(&c.env), &id),
        Err(Ok(Error::SplitAlreadyDistributed))
    );
    assert_eq!(
        c.client.try_configure_split(
            &creator,
            &id,
            &vec![&c.env, sponsor],
            &vec![&c.env, 10_000u32]
        ),
        Err(Ok(Error::ChallengeClosed))
    );
}

#[test]
fn distribution_can_follow_settlement_and_keeps_the_pool_once() {
    let c = setup();
    let id = c.create(&c.config());
    let winner = c.joined(id, 10_000);
    let loser = c.joined(id, 10_000);
    c.client.deposit(&winner, &id, &5_000);
    c.client.deposit(&loser, &id, &1_000);

    let creator = c.client.get_challenge(&id).creator;
    let sponsor = Address::generate(&c.env);
    c.client.configure_split(
        &creator,
        &id,
        &vec![&c.env, sponsor.clone()],
        &vec![&c.env, 10_000u32],
    );

    c.end(id);
    // Settle first: winners reserve the pool for the split, so nothing is
    // over-paid.
    assert_eq!(c.client.settle(&id, &winner), STAKE + 5_000);
    assert_eq!(c.client.settle(&id, &loser), STAKE - 200 + 1_000);
    assert_eq!(c.balance(&c.client.address), 200);

    let paid = c.client.distribute_rewards(&Address::generate(&c.env), &id);
    assert_eq!(paid, 200);
    assert_eq!(c.balance(&sponsor), 200);
    assert_eq!(c.balance(&c.client.address), 0);
    assert_eq!(c.client.get_challenge(&id).prize_paid, 200);
}

#[test]
fn rounding_remainder_goes_to_the_last_recipient() {
    let c = setup();
    let mut config = c.config();
    config.penalty_bps = 1_000; // pool of 100 from one loser
    let id = c.create(&config);
    let winner = c.joined(id, 10_000);
    let loser = c.joined(id, 10_000);
    c.client.deposit(&winner, &id, &5_000); // meets the target
    c.client.deposit(&loser, &id, &50);

    let creator = c.client.get_challenge(&id).creator;
    let a = Address::generate(&c.env);
    let b = Address::generate(&c.env);
    let d = Address::generate(&c.env);
    c.client.configure_split(
        &creator,
        &id,
        &vec![&c.env, a.clone(), b.clone(), d.clone()],
        &vec![&c.env, 3_333u32, 3_333u32, 3_334u32],
    );
    c.end(id);

    // Floor shares of 100 are 33 / 33 / 33; the remainder of 1 lands on the
    // last recipient, so the pool drains exactly.
    assert_eq!(
        c.client.distribute_rewards(&Address::generate(&c.env), &id),
        100
    );
    assert_eq!(c.balance(&a), 33);
    assert_eq!(c.balance(&b), 33);
    assert_eq!(c.balance(&d), 34);

    // The split is complete: it cannot be distributed or reconfigured again,
    // even while the challenge itself is still settling.
    assert_eq!(
        c.client
            .try_distribute_rewards(&Address::generate(&c.env), &id),
        Err(Ok(Error::SplitAlreadyDistributed))
    );
    assert_eq!(
        c.client.try_configure_split(
            &creator,
            &id,
            &vec![&c.env, a.clone()],
            &vec![&c.env, 10_000u32]
        ),
        Err(Ok(Error::SplitAlreadyDistributed))
    );

    // Settling afterwards returns stakes and savings without a prize share.
    assert_eq!(c.client.settle(&id, &winner), STAKE + 5_000);
    assert_eq!(c.client.settle(&id, &loser), STAKE - 100 + 50);
    assert_eq!(c.balance(&c.client.address), 0);
}

#[test]
fn distribution_requires_a_configured_split_and_a_real_challenge() {
    let c = setup();
    let id = c.create(&c.config());
    c.end(id);

    assert_eq!(
        c.client
            .try_distribute_rewards(&Address::generate(&c.env), &id),
        Err(Ok(Error::SplitNotConfigured))
    );
    assert_eq!(
        c.client
            .try_distribute_rewards(&Address::generate(&c.env), &99),
        Err(Ok(Error::NotFound))
    );
}

#[test]
fn split_cannot_be_configured_on_a_closed_challenge() {
    let c = setup();
    let id = c.create(&c.config());
    let alice = c.joined(id, 10_000);
    let bob = c.joined(id, 10_000);
    c.end(id);
    c.client.settle(&id, &alice);
    c.client.settle(&id, &bob);
    assert_eq!(c.client.get_challenge(&id).status, ChallengeStatus::Closed);

    let creator = c.client.get_challenge(&id).creator;
    assert_eq!(
        c.client.try_configure_split(
            &creator,
            &id,
            &vec![&c.env, alice],
            &vec![&c.env, 10_000u32]
        ),
        Err(Ok(Error::ChallengeClosed))
    );
}

#[test]
fn split_of_an_empty_pool_distributes_nothing_and_completes() {
    let c = setup();
    let id = c.create(&c.config());
    let winner = c.joined(id, 10_000);
    c.client.deposit(&winner, &id, &5_000);

    let creator = c.client.get_challenge(&id).creator;
    let sponsor = Address::generate(&c.env);
    c.client.configure_split(
        &creator,
        &id,
        &vec![&c.env, sponsor.clone()],
        &vec![&c.env, 10_000u32],
    );
    c.end(id);

    // Only one participant: below `min_participants`, so the pool is empty.
    assert_eq!(
        c.client.distribute_rewards(&Address::generate(&c.env), &id),
        0
    );
    assert_eq!(c.balance(&sponsor), 0);
    let split = c.client.get_reward_split(&id).unwrap();
    assert!(split.distributed);
    assert_eq!(split.total_paid, 0);
    assert_eq!(c.client.settle(&id, &winner), STAKE + 5_000);
    assert_eq!(c.balance(&c.client.address), 0);
}
