//! Upgrade of the mainnet Tansu to `build/tansu.wasm`, on the state the
//! deployed contracts hold, with two votes open across it.
//!
//! `make` builds the WASM, captures mainnet into `mainnet.json` and runs this
//! on the capture, offline. The capture holds profile data of voters: it stays
//! out of Git.

use std::rc::Rc;

use kanatoko::soroban_sdk::{
    Address, Bytes, BytesN, Env, Executable, IntoVal, Map, String, Symbol, TryFromVal, U256, Val,
    Vec, contracttype,
    testutils::{
        Address as _, Ledger as _,
        cost_estimate::{InvocationResourceLimits, NetworkInvocationResourceLimits as _},
    },
    vec,
    xdr::{ContractDataDurability, LedgerEntryData, LedgerKey, LedgerKeyContractData, ScVal},
};
use kanatoko::{ScenarioFork, mainnet};
use tansu_upgrade_rehearsal::{Reads, TANSU, differences, project_key, tansu_reads, voters};

const XLM: &str = "CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA";
const CID: &str = "bafybeihkoviema7g3gxyt6la7vd5ho32ictqbilu3wnlo3rs7ewhnp7lly";
const DAY: u64 = 24 * 3600;
/// Tansu's errors `ProposalVotingTime` and `ProposalActive`
const PROPOSAL_VOTING_TIME: &str = "Contract(401)";
const PROPOSAL_ACTIVE: &str = "Contract(402)";

/// The project whose votes the rehearsal opens, and the weight of a voter in it.
const PROJECT: &str = "stellarpgq4";
const WEIGHT: u32 = 5_000_000;

#[contracttype(crate_path = "kanatoko::soroban_sdk")]
#[derive(Clone)]
struct AnonymousVote {
    address: Address,
    weight: u32,
    encrypted_seeds: Vec<String>,
    encrypted_votes: Vec<String>,
    commitments: Vec<BytesN<96>>,
}

#[contracttype(crate_path = "kanatoko::soroban_sdk")]
#[derive(Clone)]
enum Vote {
    AnonymousVote(AnonymousVote),
}

/// The build of Tansu to upgrade to.
fn wasm() -> std::vec::Vec<u8> {
    let path = std::env::var("TANSU_WASM").unwrap_or("build/tansu.wasm".into());
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}. Run `make build` first"))
}

/// Call a contract. While capturing, Kanatoko hides the text of a panic: print
/// the failure first.
fn call<R: TryFromVal<Env, Val>>(
    fork: &ScenarioFork,
    contract: &Address,
    function: &str,
    args: impl IntoVal<Env, Vec<Val>>,
) -> R {
    fork.try_invoke(contract, function, args)
        .unwrap_or_else(|failure| {
            println!("{function}: {:?}", failure.kind);
            panic!("{function}: {:?}", failure.kind)
        })
}

fn advance(env: &Env, seconds: u64) {
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + seconds);
    env.ledger()
        .set_sequence_number(env.ledger().sequence() + (seconds / 5) as u32);
}

/// An anonymous ballot of `WEIGHT` for `choice` (0 approve, 1 reject), as long
/// as those of the dApp: it encrypts each value with RSA-2048, in base64.
fn ballot(fork: &ScenarioFork, key: &Bytes, voter: &Address, choice: u32) -> Vote {
    let env = fork.env();
    let tansu = fork.contract(TANSU);
    let mut votes = vec![env, 0u128, 0, 0];
    votes.set(choice, 1);
    let seed = U256::from_u32(env, 7);
    let seeds = vec![env, seed.clone(), seed.clone(), seed];
    let hidden = String::from_str(env, &"A".repeat(344));
    let hidden = vec![env, hidden.clone(), hidden.clone(), hidden];
    Vote::AnonymousVote(AnonymousVote {
        address: voter.clone(),
        weight: WEIGHT,
        encrypted_seeds: hidden.clone(),
        encrypted_votes: hidden,
        commitments: call(
            fork,
            &tansu,
            "build_commitments_from_votes",
            (key.clone(), votes, seeds),
        ),
    })
}

/// Who takes part, found in the captured state: the maintainer who executes,
/// the proposers of the two votes, and the voters of the first one.
fn cast(fork: &ScenarioFork, key: &Bytes) -> (Address, [Address; 2], [Address; 2]) {
    let env = fork.env();
    let tansu = fork.contract(TANSU);
    let can_vote = |address: &Address| {
        call::<u32>(
            fork,
            &tansu,
            "get_max_weight",
            (key.clone(), address.clone()),
        ) == WEIGHT
    };
    let project = call::<Map<Symbol, Val>>(fork, &tansu, "get_project", (key.clone(),));
    let maintainers = project.get(Symbol::new(env, "maintainers")).unwrap();
    let maintainers = Vec::<Address>::try_from_val(env, &maintainers).unwrap();
    let executor = maintainers.iter().find(can_vote).unwrap();
    let other = maintainers.iter().find(|m| *m != executor).unwrap();
    let mut members = voters(env, &tansu, key, 0)
        .into_iter()
        .filter(|voter| !maintainers.contains(voter) && can_vote(voter));
    let mut next = || members.next().expect("three voters of the first proposal");
    let proposer = next();
    (executor, [proposer, other], [next(), next()])
}

/// Execute with the tallies and seeds of these numbers of ballots.
fn execute(
    fork: &ScenarioFork,
    key: &Bytes,
    maintainer: &Address,
    id: u32,
    approve: u32,
    reject: u32,
) -> Result<std::string::String, std::string::String> {
    let env = fork.env();
    let tallies = vec![
        env,
        u128::from(approve * WEIGHT),
        u128::from(reject * WEIGHT),
        0,
    ];
    let seed = U256::from_u32(env, (approve + reject) * WEIGHT * 7);
    let seeds = vec![env, seed.clone(), seed.clone(), seed];
    fork.try_invoke::<Vec<Symbol>>(
        &fork.contract(TANSU),
        "execute",
        (
            maintainer.clone(),
            key.clone(),
            id,
            Some(tallies),
            Some(seeds),
        ),
    )
    .map(|status| status.get_unchecked(0).to_string())
    .map_err(|failure| format!("{:?}", failure.kind))
}

/// Copy the ballot `voter` cast on an open vote under made-up addresses,
/// straight into the local ledger. Returns the `count` voters.
fn copy_ballot(
    fork: &ScenarioFork,
    key: &Bytes,
    id: u32,
    voter: &Address,
    count: u32,
) -> Vec<Address> {
    let env = fork.env();
    let ballot_key = |voter: &Address| {
        let key: Val = (Symbol::new(env, "Vote"), key.clone(), id, voter.clone()).into_val(env);
        LedgerKeyContractData {
            contract: (&fork.contract(TANSU)).into(),
            key: ScVal::try_from_val(env, &key).unwrap(),
            durability: ContractDataDurability::Temporary,
        }
    };
    let cast = Rc::new(LedgerKey::ContractData(ballot_key(voter)));
    let (entry, live_until) = env.host().get_ledger_entry(&cast).unwrap().unwrap();
    let mut voters = vec![env, voter.clone()];
    while voters.len() < count {
        let voter = Address::generate(env);
        let copy_key = ballot_key(&voter);
        let mut copy = (*entry).clone();
        let LedgerEntryData::ContractData(data) = &mut copy.data else {
            panic!("a ballot is contract data")
        };
        data.key = copy_key.key.clone();
        let copy_key = Rc::new(LedgerKey::ContractData(copy_key));
        env.host()
            .add_ledger_entry(&copy_key, &Rc::new(copy), live_until)
            .unwrap();
        voters.push_back(voter);
    }
    voters
}

fn set_voters(fork: &ScenarioFork, key: &Bytes, id: u32, voters: &Vec<Address>) {
    let env = fork.env();
    env.as_contract(&fork.contract(TANSU), || {
        env.storage()
            .persistent()
            .set(&(Symbol::new(env, "Voters"), key.clone(), id), voters);
    });
}

/// The instructions `proof` takes on the ballots of `voters`, which approve.
fn proof_instructions(fork: &ScenarioFork, key: &Bytes, id: u32, voters: &Vec<Address>) -> i64 {
    let env = fork.env();
    let tansu = fork.contract(TANSU);
    set_voters(fork, key, id, voters);
    let proposal = call::<Val>(fork, &tansu, "get_proposal", (key.clone(), id));
    let weight = voters.len() * WEIGHT;
    let tallies = vec![env, u128::from(weight), 0, 0];
    let seed = U256::from_u32(env, weight * 7);
    let seeds = vec![env, seed.clone(), seed.clone(), seed];
    let args = (key.clone(), proposal, tallies, seeds);
    assert!(call::<bool>(fork, &tansu, "proof", args));
    env.cost_estimate().resources().instructions
}

/// The reads as they are without `vote_data.token_contract`, which v5 dropped.
fn without_token_contract(reads: &Reads) -> Reads {
    fn strip(value: &ScVal) -> ScVal {
        match value {
            ScVal::Map(Some(map)) => {
                let entries: std::vec::Vec<_> = map
                    .iter()
                    .filter(|e| match &e.key {
                        ScVal::Symbol(s) if s.0.to_utf8_string_lossy() == "token_contract" => {
                            assert_eq!(e.val, ScVal::Void, "a proposal weighted by a token");
                            false
                        }
                        _ => true,
                    })
                    .map(|e| {
                        let mut e = e.clone();
                        e.val = strip(&e.val);
                        e
                    })
                    .collect();
                ScVal::Map(Some(kanatoko::soroban_sdk::xdr::ScMap(
                    entries.try_into().unwrap(),
                )))
            }
            ScVal::Vec(Some(items)) => {
                let items: std::vec::Vec<_> = items.iter().map(strip).collect();
                ScVal::Vec(Some(kanatoko::soroban_sdk::xdr::ScVec(
                    items.try_into().unwrap(),
                )))
            }
            other => other.clone(),
        }
    }
    reads
        .iter()
        .map(|(label, value)| {
            (
                label.clone(),
                value.as_ref().map(strip).map_err(Clone::clone),
            )
        })
        .collect()
}

/// A short form of what a getter returned.
fn outcome(read: Option<&Result<ScVal, std::string::String>>) -> std::string::String {
    match read {
        Some(Ok(_)) => "a value".into(),
        Some(Err(error)) => format!("error {error}"),
        None => "not read, as the project list fails".into(),
    }
}

#[test]
fn mainnet_state_survives_the_upgrade() {
    let tansu_main = wasm();
    let mut runner = mainnet().cache("mainnet.json").rpc_rate_limit(3);
    if let Ok(url) = std::env::var("MAINNET_RPC_URL") {
        runner = runner.rpc_url(url);
    }
    let runner = if std::env::var("REHEARSAL_CAPTURE").is_ok() {
        runner
    } else {
        runner.offline()
    };
    runner
        .run(|fork| {
            let env = fork.env();
            let limits = InvocationResourceLimits::mainnet();
            env.cost_estimate().enforce_resource_limits(limits.clone());
            fork.mock_all_auths();
            let tansu = fork.contract(TANSU);
            let key = project_key(env, PROJECT);
            let ends_at = env.ledger().timestamp() + 7 * DAY;
            println!("Mainnet state of ledger {}", env.ledger().sequence());
            println!(
                "Mainnet limits are on: {} instructions and {} bytes of memory for each call, and those on entries and events",
                limits.instructions, limits.mem_bytes
            );
            let version = call::<u32>(fork, &tansu, "version", ());
            if version != 4 {
                println!("Mainnet runs version {version}, this rehearsal starts from 4");
                panic!("the upgrade to rehearse is over");
            }
            let (executor, proposers, voters) = cast(fork, &key);

            // Two votes open on the deployed code. A member proposes the first
            // and another member votes on it. A maintainer proposes the second
            // and the other maintainer votes on it. A local account gives the
            // proposers the XLM of the deposit.
            let xlm = fork.contract(XLM);
            let funder = fork.local_account("funder");
            fork.fund_local_account(&funder, 1_000 * 10_000_000);
            for proposer in &proposers {
                call::<()>(
                    fork,
                    &xlm,
                    "transfer",
                    (funder.clone(), proposer.clone(), 100_000_000i128),
                );
            }
            let cid = String::from_str(env, CID);
            let [first, second] = proposers.map(|proposer| {
                call::<u32>(
                    fork,
                    &tansu,
                    "create_proposal",
                    (
                        proposer,
                        key.clone(),
                        String::from_str(env, "Rehearsal"),
                        cid.clone(),
                        ends_at,
                        false,
                        None::<Vec<u32>>,
                        None::<Address>,
                    ),
                )
            });
            println!("Opened votes {first} and {second} on version 4");
            for (voter, id) in [(&voters[0], first), (&executor, second)] {
                let vote = ballot(fork, &key, voter, 0);
                call::<()>(fork, &tansu, "vote", (voter.clone(), key.clone(), id, vote));
            }

            // Tansu's own upgrade path
            let admin = fork
                .invoke::<Map<Symbol, Val>>(&tansu, "get_admins_config", ())
                .get(Symbol::new(env, "admins"))
                .map(|v| {
                    Vec::<Address>::try_from_val(env, &v)
                        .unwrap()
                        .get_unchecked(0)
                })
                .unwrap();
            // Installs the code. A plain upload would look its hash up in the
            // capture, which knows the build of the day it was taken only.
            let copy = fork.deploy(&tansu_main, (admin.clone(), xlm.clone(), admin.clone()));
            let Some(Executable::Wasm(hash)) = copy.executable() else {
                panic!("the copy runs a WASM")
            };
            call::<()>(
                fork,
                &tansu,
                "propose_upgrade",
                (admin.clone(), hash, None::<u32>),
            );
            advance(env, DAY);

            // Both maintainers hold a ballot on the second vote, the proposer's
            // automatic one included. No member voted. Version 4 waits for
            // the end all the same.
            let days_left = (ends_at - env.ledger().timestamp()) / DAY;
            let on_v4 = execute(fork, &key, &executor, second, 1, 0);
            println!("Vote {second} on version 4, {days_left} days before its end: {on_v4:?}");
            assert_eq!(on_v4, Err(PROPOSAL_VOTING_TIME.into()));

            let before = tansu_reads(fork);
            call::<()>(fork, &tansu, "finalize_upgrade", (admin, true));
            assert_eq!(call::<u32>(fork, &tansu, "version", ()), 5);

            // Everything stored reads the same, less the dropped field
            let after = tansu_reads(fork);
            let changed = differences(&before, &after);
            let unexpected = differences(&without_token_contract(&before), &after);
            let count = |getter| before.keys().filter(|l| l.ends_with(getter)).count();
            println!(
                "Read {} projects and {} votes",
                count(" get_project"),
                count(" get_proposal")
            );
            println!(
                "Upgraded to version 5: {} reads compared, {} changed, {} of them unexpected",
                before.len(),
                changed.len(),
                unexpected.len()
            );
            // Most of the reads depend on the project list: show one that
            // fails by itself first
            let fails = |label: &&std::string::String| matches!(after.get(*label), Some(Err(_)));
            if let Some(label) = unexpected.iter().find(fails).or(unexpected.first()) {
                println!("Unexpected, for example: {label}");
                println!("  before: {}", outcome(before.get(label)));
                println!("  after:  {}", outcome(after.get(label)));
                panic!("the new code reads the stored state differently");
            }

            // The same call, at the same time and with the same ballots,
            // executes the second vote on version 5. It is then closed to the
            // members who did not vote.
            let days_left = (ends_at - env.ledger().timestamp()) / DAY;
            let on_v5 = execute(fork, &key, &executor, second, 1, 0);
            println!("Vote {second} on version 5, {days_left} days before its end: {on_v5:?}");
            assert_eq!(on_v5, Ok("Approved".into()));
            let late = ballot(fork, &key, &voters[0], 1);
            let late = fork.try_invoke::<()>(
                &tansu,
                "vote",
                (voters[0].clone(), key.clone(), second, late, None::<String>),
            );
            let late = format!("{:?}", late.unwrap_err().kind);
            println!("A member votes on it after that: {late}");
            assert_eq!(late, PROPOSAL_ACTIVE);

            // The first vote takes another ballot on the new code, with the
            // argument version 5 added
            let voter = voters[1].clone();
            let vote = ballot(fork, &key, &voter, 0);
            let old_call = fork.try_invoke::<()>(
                &tansu,
                "vote",
                (voter.clone(), key.clone(), first, vote.clone()),
            );
            assert!(old_call.is_err());
            call::<()>(
                fork,
                &tansu,
                "vote",
                (voter, key.clone(), first, vote, None::<String>),
            );

            // How many ballots `proof` can sum: the only calls made without
            // the limits, to see by how much they pass or miss
            let voted = tansu_upgrade_rehearsal::voters(env, &tansu, &key, first);
            env.cost_estimate().disable_resource_limits();
            let (mut fits, mut over) = (1, 64);
            let many = copy_ballot(fork, &key, first, &voters[0], over);
            let proof = |count| proof_instructions(fork, &key, first, &many.slice(..count));
            assert!(proof(fits) <= limits.instructions);
            assert!(proof(over) > limits.instructions);
            while over - fits > 1 {
                let count = (fits + over) / 2;
                if proof(count) <= limits.instructions {
                    fits = count;
                } else {
                    over = count;
                }
            }
            for (count, side) in [(fits, "within"), (over, "over")] {
                println!(
                    "Proof of {count} ballots: {} instructions, {side} the limit of {}",
                    proof(count),
                    limits.instructions
                );
            }
            env.cost_estimate().enforce_resource_limits(limits);
            set_voters(fork, &key, first, &voted);

            // No maintainer holds a ballot on it: it executes after its end
            assert_eq!(
                execute(fork, &key, &executor, first, 2, 0),
                Err(PROPOSAL_VOTING_TIME.into())
            );
            advance(env, 7 * DAY);
            let status = execute(fork, &key, &executor, first, 2, 0);
            println!("Vote {first} on version 5, after its end: {status:?}");
            assert_eq!(status, Ok("Approved".into()));
        })
        .unwrap();
}
