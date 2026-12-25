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

Measured on 25 December 2026, on the state of ledger 66173510. A later run captures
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

**Why 31 reads changed.** Version 5 drops the field `token_contract` from
`vote_data` ([`3322939`](https://github.com/Consulting-Manao/tansu/commit/3322939)).
So each of the 27 votes reads without it, and so do the 4 pages that list them.
The field was empty in every one. Voting weights did not change.

`vote` also takes one more argument in version 5, for a comment. A call made
the version 4 way fails, and the test checks that too.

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
Mainnet state of ledger 66173510
Opened votes 24 and 25 on version 4
Read 11 projects and 27 votes
Upgraded to version 5: 241 reads compared, 31 changed, 0 of them unexpected
Vote 24 executed after its end, ballots cast: 2, result: Ok("Approved")
Vote 25 executed after its end, ballots cast: 1, result: Ok("Approved")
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
- Fees and resource limits: the limits are off.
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
