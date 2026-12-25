# Tansu upgrade rehearsal

This runs the upgrade of the deployed [Tansu](https://tansu.dev) contract, from
version 4 to the current `main` (version 5), on a copy of its mainnet state. It is
an independent experiment, not part of Tansu.

The test captures the entries the contract holds now and opens two anonymous
votes on the deployed code. It then goes through Tansu's own upgrade:
`propose_upgrade`, 24 hours of ledger time, `finalize_upgrade`. It compares what
the getters return before and after, and finishes both votes on the new code.
Everything after the capture runs locally: nothing is sent to the network.

## Result

Measured on 25 December 2026, on the state of ledger 66180583. A later run captures
later state, and its counts can differ.

| | |
| --- | --- |
| Deployed code | version 4, WASM `0c254b05…894984` |
| New code | Tansu [`73e6fea`](https://github.com/Consulting-Manao/tansu/commit/73e6fea598b312a7553de0e211ec656c6914f39f), version 5 |
| State read | 11 projects, 27 votes (25 stored, 2 opened by the test) |
| Reads compared | 241 |
| Changed | 31 |
| Changed for another reason than the one below | 0 |
| Votes opened before the upgrade and executed after it | 2 of 2 |
| Resource limits | mainnet's, on for every call but the `proof` measurement below |

**Why 31 reads changed.** Version 5 drops the field `token_contract` from
`vote_data` ([`3322939`](https://github.com/Consulting-Manao/tansu/commit/3322939)).
So each of the 27 votes reads without it, and so do the 4 pages that list them.
The field was empty in every one. Voting weights did not change.

`vote` also takes one more argument in version 5, for a comment. A call made
the version 4 way fails, and the test checks that too.

## A vote open during the upgrade

Version 5 adds early execution. A maintainer can execute a proposal before its end,
"[once the project's finality threshold of its maintainers voted on it](https://github.com/Consulting-Manao/tansu/blob/73e6fea598b312a7553de0e211ec656c6914f39f/website/docs/developers/governance.mdx#L105-L112)". The
rule is checked when `execute` is called, so it also applies to a vote opened on
version 4.

The test opens such a vote in `stellarpgq4`, the project of a finished round, which has
two maintainers and a threshold of 66%. One maintainer proposes it, which casts an
automatic abstain ballot of weight 0. The other approves it with its mainnet weight,
5,000,000. No other member votes.

| The same `execute` call, 6 days before the end of the vote | Answer |
| --- | --- |
| Version 4, just before the upgrade | error 401, `ProposalVotingTime` |
| Version 5, just after it | executed, `Approved` |
| A member tries to vote after that | error 402, `ProposalActive` |

The same page says that "executing ends the vote for everyone who has not voted".
The other vote of the test has only members' ballots. Version 5 refuses to execute it
early, and executes it after its end.

For comparison, the execution delay is fixed when a vote opens:
"[Proposals keep the execution delay they had when they were created](https://github.com/Consulting-Manao/tansu/blob/73e6fea598b312a7553de0e211ec656c6914f39f/docs/operations.md?plain=1#L328)".
For an upgrade, the release steps ask for
"[no active proposal that the new code could not finish](https://github.com/Consulting-Manao/tansu/blob/73e6fea598b312a7553de0e211ec656c6914f39f/docs/operations.md?plain=1#L180)". The documents at
this commit do not mention early execution of votes opened before the upgrade.

## How many ballots `proof` can sum

`proof` checks the tallies of an anonymous vote against its ballots, one by one. It is
a read, and a simulation allows it the 400 million instructions of a transaction.

| Ballots | Instructions on version 5 | |
| --- | --- | --- |
| 30 | 394.5 million | within the limit |
| 31 | 406.8 million | over it |

The document on operations says that
"[`proof` passes that limit at about 37 anonymous ballots, so the dApp checks the tally in the browser instead](https://github.com/Consulting-Manao/tansu/blob/73e6fea598b312a7553de0e211ec656c6914f39f/docs/operations.md?plain=1#L508-L509)".
Most of the cost is a BLS12-381 G1 multiplication. A settings upgrade on 4 November
2026 ([ledger 65305114](https://horizon.stellar.org/ledgers/65305114)) raised its price
on mainnet from 2,458,985 to 3,110,211 instructions. Recalculated at the old price, the
same calls fit up to 36 ballots and pass the limit at 37. The sentence was
[added on 7 November](https://github.com/Consulting-Manao/tansu/commit/394d1b088635489e313efba72491aefdb1ef3ab8).
The `soroban-env-host` in the lockfile of that commit,
[29.0.1](https://github.com/Consulting-Manao/tansu/blob/394d1b088635489e313efba72491aefdb1ef3ab8/Cargo.lock#L1504-L1505),
has [the old price](https://docs.rs/crate/soroban-env-host/29.0.1/source/src/budget.rs#562).

The dApp does not call `proof`, and `execute` does not sum the ballots.

The test casts one ballot on a vote in `stellarpgq4` and copies it under made-up
addresses in the local state. Each ballot has a weight of 5,000,000, three commitments
and six encrypted strings of 344 characters, the length the dApp's RSA-2048 encryption
gives. The strings are filler, which `proof` does not read. These calls run with the
limits off, to show by how much they pass or miss.

## Run it

You need Rust through [rustup](https://rustup.rs), `make`, and the
[Stellar CLI](https://github.com/stellar/stellar-cli) 30.0.1.

```sh
make
```

This fetches Tansu at the pinned commit, builds its contract, captures mainnet into
`mainnet.json` and runs the test on it. The capture reads a public RPC and can take
several minutes: it took about five here. If it keeps failing, set `MAINNET_RPC_URL`
to another RPC. The run ends with:

```text
Mainnet state of ledger 66180583
Mainnet limits are on: 400000000 instructions and 41943040 bytes of memory for each call, and those on entries and events
Opened votes 24 and 25 on version 4
Vote 25 on version 4, 6 days before its end: Err("Contract(401)")
Read 11 projects and 27 votes
Upgraded to version 5: 241 reads compared, 31 changed, 0 of them unexpected
Vote 25 on version 5, 6 days before its end: Ok("Approved")
A member votes on it after that: Contract(402)
Proof of 30 ballots: 394492923 instructions, within the limit of 400000000
Proof of 31 ballots: 406816443 instructions, over the limit of 400000000
Vote 24 on version 5, after its end: Ok("Approved")
```

`make rehearse` repeats the test on the last capture, without network.

Once mainnet runs version 5, the test stops and says so: it starts from version 4.

Tansu comes from [its maintainer's Radicle seed](https://radicle.consulting-manao.com),
since the project is developed on Radicle. If the seed does not answer, the script
uses the GitHub mirror. The commit hash is the same either way.

The test is [`tests/upgrade.rs`](tests/upgrade.rs); the list of reads is in
[`src/lib.rs`](src/lib.rs).

## Break it on purpose

```sh
make break
```

This adds one field to the stored struct `Project`
([the patch](scripts/project-field.patch)), runs both sets of tests and undoes the
change. Tansu's 194 tests pass, because they create their own state. The rehearsal
fails, because the new code can no longer read the projects already stored: 240 of
the 241 reads change.

## What it does not show

- Signatures: every authorization is mocked.
- Fees, the size of transactions, and the upload of the new WASM. The limits are the
  ones the Soroban SDK has for mainnet. They matched the network's settings on 25
  December 2026.
- Restoring archived entries: they read as if they were live.
- Tansu's release build: the WASM is built locally, not in its release image.
- The dApp, or votes encrypted by it: the ballots here use fixed test values.

The test also gives the two proposers 10 XLM each for the deposit.

## Why the capture is not here

To read a voter's weight, the contracts load the voter's member entry. It also holds
their Discord and GitHub handles and a hash of their email. A member can remove
these from the chain, but not from someone else's Git history. So `mainnet.json`
stays on the machine that made it, and Git ignores it. Please do not publish yours.

## Kanatoko

[Kanatoko](https://github.com/roman-karpovich/kanatoko) is a Rust library that
captures the state of deployed Soroban contracts at one ledger and replays it
offline in `cargo test`. I am its author.

The test code was written with Claude Code.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your choice. The patch in
`scripts/` quotes a few lines of Tansu's source, which is under
[its own licence](licenses/tansu.txt).
