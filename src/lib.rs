//! Reads of the deployed Tansu, to run before and after a change of code.

use std::collections::{BTreeMap, BTreeSet};

use kanatoko::ScenarioFork;
use kanatoko::soroban_sdk::{
    Address, Bytes, Env, IntoVal, Symbol, TryFromVal, Val, Vec, xdr::ScVal,
};

pub const TANSU: &str = "CDXINK2T3P46M4LWK35FVIXXHJ2XHAS4FOVCGVPJ63YV5OVTM24IY5BI";

pub type Reads = BTreeMap<String, Result<ScVal, String>>;

/// Call a getter, and keep its value or its error under `label`.
pub fn read(
    fork: &ScenarioFork,
    out: &mut Reads,
    label: String,
    contract: &Address,
    function: &str,
    args: impl IntoVal<Env, Vec<Val>>,
) -> Option<ScVal> {
    let result = fork
        .try_invoke::<Val>(contract, function, args)
        .map(|val| ScVal::try_from_val(fork.env(), &val).unwrap())
        .map_err(|failure| format!("{:?}", failure.kind));
    let value = result.clone().ok();
    out.insert(label, result);
    value
}

/// Every address inside a value.
fn addresses(value: &ScVal, found: &mut BTreeSet<String>) {
    match value {
        ScVal::Address(address) => {
            found.insert(address.to_string());
        }
        ScVal::Vec(Some(items)) => items.iter().for_each(|item| addresses(item, found)),
        ScVal::Map(Some(entries)) => entries.iter().for_each(|e| addresses(&e.val, found)),
        _ => {}
    }
}

/// The value of a field of a struct.
pub fn field<'a>(value: &'a ScVal, name: &str) -> Option<&'a ScVal> {
    let ScVal::Map(Some(entries)) = value else {
        return None;
    };
    entries
        .iter()
        .find(|e| matches!(&e.key, ScVal::Symbol(s) if s.0.to_utf8_string_lossy() == name))
        .map(|e| &e.val)
}

pub fn text(value: &ScVal) -> String {
    match value {
        ScVal::String(s) => s.0.to_utf8_string_lossy(),
        ScVal::Symbol(s) => s.0.to_utf8_string_lossy(),
        ScVal::Vec(Some(items)) => items
            .iter()
            .map(text)
            .collect::<std::vec::Vec<_>>()
            .join(","),
        ScVal::U32(n) => n.to_string(),
        ScVal::U64(n) => n.to_string(),
        ScVal::Bool(b) => b.to_string(),
        other => format!("{other:?}"),
    }
}

pub fn project_key(env: &Env, name: &str) -> Bytes {
    env.crypto()
        .keccak256(&Bytes::from_slice(env, name.as_bytes()))
        .into()
}

pub fn total_proposals(env: &Env, tansu: &Address, key: &Bytes) -> u32 {
    env.as_contract(tansu, || {
        env.storage()
            .persistent()
            .get(&(Symbol::new(env, "DaoTotalProposals"), key.clone()))
            .unwrap_or(0)
    })
}

pub fn voters(env: &Env, tansu: &Address, key: &Bytes, id: u32) -> Vec<Address> {
    env.as_contract(tansu, || {
        env.storage()
            .persistent()
            .get(&(Symbol::new(env, "Voters"), key.clone(), id))
            .unwrap_or(Vec::new(env))
    })
}

/// Everything the getters of Tansu return: each project with its settings,
/// members and proposals, and the weight of each address found in them.
pub fn tansu_reads(fork: &ScenarioFork) -> Reads {
    let env = fork.env();
    let tansu = fork.contract(TANSU);
    let mut out = Reads::new();
    read(
        fork,
        &mut out,
        "admins".into(),
        &tansu,
        "get_admins_config",
        (),
    );

    let mut names = std::vec::Vec::new();
    for page in 0..2u32 {
        let label = format!("projects page {page}");
        if let Some(ScVal::Vec(Some(projects))) =
            read(fork, &mut out, label, &tansu, "get_projects", (page,))
        {
            names.extend(projects.iter().map(|p| text(field(p, "name").unwrap())));
        }
    }

    for name in names {
        let key = project_key(env, &name);
        for getter in [
            "get_project",
            "get_badges",
            "get_commit",
            "get_sub_projects",
            "get_nqg_contract",
            "get_anonymous_voting_config",
            "get_attestation_threshold",
        ] {
            read(
                fork,
                &mut out,
                format!("{name} {getter}"),
                &tansu,
                getter,
                (key.clone(),),
            );
        }

        let mut people = BTreeSet::new();
        for getter in ["get_project", "get_badges"] {
            if let Ok(value) = &out[&format!("{name} {getter}")] {
                addresses(value, &mut people);
            }
        }
        let total = total_proposals(env, &tansu, &key);
        for page in 0..total.div_ceil(9) {
            read(
                fork,
                &mut out,
                format!("{name} get_dao {page}"),
                &tansu,
                "get_dao",
                (key.clone(), page),
            );
        }
        for id in 0..total {
            for getter in ["get_proposal", "get_conflict_of_interest", "get_veto"] {
                read(
                    fork,
                    &mut out,
                    format!("{name} #{id:02} {getter}"),
                    &tansu,
                    getter,
                    (key.clone(), id),
                );
            }
            for voter in voters(env, &tansu, &key, id) {
                addresses(
                    &ScVal::try_from_val(env, &voter.to_val()).unwrap(),
                    &mut people,
                );
            }
        }
        for person in people {
            let address = Address::from_str(env, &person);
            read(
                fork,
                &mut out,
                format!("{name} weight {person}"),
                &tansu,
                "get_max_weight",
                (key.clone(), address.clone()),
            );
            read(
                fork,
                &mut out,
                format!("member {person}"),
                &tansu,
                "get_member",
                (address,),
            );
        }
    }
    out
}

/// The labels whose value or error differs.
pub fn differences(before: &Reads, after: &Reads) -> std::vec::Vec<String> {
    let labels: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    labels
        .into_iter()
        .filter(|label| before.get(*label) != after.get(*label))
        .cloned()
        .collect()
}
