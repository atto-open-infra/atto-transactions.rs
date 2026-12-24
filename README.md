# atto-transactions.rs

Distributed atomic transaction coordination. Public reusable component of [Atto Open Infra](https://github.com/atto-open-infra). Initial design; capabilities below are planned, not verified.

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
