# Changelog

## Unreleased

- `stellar.engine` runs WebAssembly in Blood, with the same results and the same count of instructions as the engine of the network.
- `stellar.machine` runs contracts on it without the official host. It can do calls of protocol 30 that only read and write storage, and says so when a call needs more. `stellar.host` stays what ledgers are applied with.
- `stellar.curves` and `stellar.lattice` have the points and pairings of BLS12-381 and BN254, and ML-DSA signatures. With them `stellar.machine` can do the functions of the host for curves, Poseidon and ML-DSA.
- `apply-bench both` applies ledgers with the official host and compares every call that the new machine can do.
- `apply-bench replay` finds out from an archive which network it is from.

## 0.1.0 (2026-12-31)

First release, for Blood 0.0.28 and the versions 0 to 30 of the Stellar protocol.
