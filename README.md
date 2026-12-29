# atto-transactions.rs

Distributed atomic transaction coordination. Public reusable component of [Atto Open Infra](https://github.com/atto-open-infra). Local Linux coordinator journal implemented. Networked participants and replication remain planned.

Run `cargo test` on Linux with Rust 1.89+. Use a dedicated stable private directory with directory locking, atomic rename and sync. Never delete, replace, corrupt or roll back records. Retention grows with transactions. Each request binds a unique ID, 1–64 participant IDs and up to 64 KiB of canonical request bytes. Authenticate votes externally and persist participant intents before PreparedBy. After I/O errors resolve by identical request. Unknown covers missing and incomplete records. Prepared is undecided. Always inspect the returned decision, even on abort. This journal does not validate reads, send notifications, apply writes or implement participant storage.

## Architecture and API

Define transaction IDs, participant prepare/commit/abort, durable decisions and recovery; document isolation levels and blocking behavior under partition.

## Dependencies and boundaries

- [atto-wal.rs](https://github.com/atto-open-infra/atto-wal.rs)
- [atto-fencing.rs](https://github.com/atto-open-infra/atto-fencing.rs)

These are proposed dependencies. No private Atto Infra dependency; product control planes and billing are out of scope.

## Correctness and testing

No contradictory durable commit decisions; test coordinator crash at every transition. Document failure assumptions, bounded memory, cancellation, deadlines and retry behavior. Add deterministic simulation, negative tests and formal safety/liveness models. Publish executable conformance evidence; distinguish unexecuted from passing tests.

## Implementation policy

Rust first; progressively implement components in Atto as compiler/runtime support matures. Preserve full AOT, zero-GC capable Atto execution, deterministic reclamation and single/multithread parity where applicable. Provide versioned Rust APIs and Atto bindings.

**Python is blacklisted:** no Python source, scripts, tests, benchmarks, notebooks, generators, build tools, CI/CD or Python runtime/package dependencies. Use Rust, Atto, shell or declarative tooling.

## Roadmap

1. Specify protocol, state transitions and failure model.
2. Implement minimal Rust reference and deterministic tests.
3. Qualify crash recovery, partitions and interoperability.
4. Publish stable interfaces and add Atto implementation/bindings.

## Development

Build commands will be documented once code exists. Follow organization governance; use PRs and AI model/flavor attribution. Do not claim production readiness without evidence.

## Mandatory implementation gates

- Define versioned contracts, explicit failure assumptions and compatibility before implementation.
- Atto execution is fully AOT; no interpreter fallback. JIT is limited to optimization and instrumentation. Static and dynamic linking and dispatch are permitted.
- Enforce deterministic reclamation, bounded memory and cancellation cleanup; qualify single-threaded and multithreaded execution where applicable.
- Pin and review dependencies, use least-privilege CI, prohibit secret leakage and require reproducible negative tests.
- Enforce the Python blacklist in CI, including tracked source and build dependencies; documentation alone is not enforcement.
- Record AI model/flavor in commits and PR metadata. Require reviewed changes and explicit evidence before release.

## Three-process host check

Run `sh integration/run.sh` with sibling atto-locks.rs at
`8a2431bb785205d431d712657c52e4a837049d6e` or pass its absolute checkout
path. Five trials each start three processes, verify 60 guarded increments
and check agreement after three simulated prepare votes and a late abort.
Counter increments are independent of the transaction. This tests neither
atomic multi-store writes nor cross-machine consensus.
