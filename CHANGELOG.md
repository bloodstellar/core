# Changelog

## Unreleased

- `stellar.engine` runs WebAssembly in Blood, with the same results and the same count of instructions as the engine of the network. What a program asks of its host goes through the trait `Env<W>`, where `W` is whatever the host needs besides itself. The host also decides how large memory and tables may be.
- `stellar.machine` runs contracts on it without the official host. It does calls of protocol 30, with every function that the host has: values, storage and lifetimes, contracts that call each other and make new ones, assets, permissions, random numbers, and all of the cryptography. `stellar.host` stays what ledgers are applied with.
- `stellar.curves` has the points and pairings of BLS12-381 and BN254, and `stellar.lattice` checks ML-DSA signatures. Both are for public data only, as they do not take the same time for all numbers.
- `apply-bench both` applies ledgers with the official host and compares every call that the new machine can do. It fails if the two differ anywhere.
- `apply-bench replay` finds out from an archive which network it is from.

## 0.1.0 (2026-12-31)

First release, for Blood 0.0.28 and the versions 0 to 30 of the Stellar protocol.
