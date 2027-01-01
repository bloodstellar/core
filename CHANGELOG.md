# Changelog

## 0.4.0 (2027-01-01)

Still for Blood 0.0.30 and the versions 0 to 30 of the Stellar protocol. To move to it, change the tag in your `package.blood`, then run `blood pkg update`. Code that works with buckets, makes a `stellar.live.Ledger` or matches on every `Network` has to change, see below.

- `follow` is a node that follows mainnet: it keeps the whole state on your disk, closes each ledger by itself as soon as the validators have agreed on it, and checks that the network got the same hash. Programs on the same computer can ask it for entries and try calls over JSON-RPC. It also follows futurenet, whose state is small enough for memory.
- `stellar.node` is the package behind it.
- `stellar.buckets` can leave large buckets in a store, find single entries in them and merge them there. What works with buckets now needs a `stellar.buckets.Store`. Programs that hold everything in memory provide `stellar.buckets.NoStore`.
- `stellar.live` knows futurenet too, and can ask peers for ledgers that were missed. Its `Ledger` has what the validators agreed on and the set of transactions, in the new fields `value` and `set`. Code that makes a `Ledger` or matches on every `Network` has to name the new ones.

## 0.3.0 (2027-01-01)

Still for Blood 0.0.30 and the versions 0 to 30 of the Stellar protocol. To move to it, change the tag in your `package.blood`, then run `blood pkg update`. Nothing that you had stops working: `stellar.host` is still there.

- `stellar.machine.Trials` tries calls without the official host: it finds out which entries, permissions and work a call needs, and says why it fails. With `stellar.machine.Machine`, a program can now try calls and close ledgers in Blood alone.
- `apply-bench` and `town` no longer need Rust. They run contracts on `stellar.machine`, and close all 602,239 ledgers of futurenet with the headers that the network has.
- `apply-bench both` is now a program of its own, `both`. It is what still needs the official host.

## 0.2.0 (2027-01-01)

For Blood 0.0.30, and still the versions 0 to 30 of the Stellar protocol. To move to it, change the tag in your `package.blood` and `toolchain` to `0.0.30`, then run `blood pkg update`.

- `stellar.live` listens to a node of a public network as a peer and tells what it hears: waiting transactions, votes of validators, and ledgers as soon as the usual validators have signed them. `live` shows that in a terminal, or prints it as text.
- `stellar.overlay` no longer fails on a message of which the last one to four bytes have yet to come.
- `stellar.engine` runs WebAssembly in Blood, with the same results and the same count of instructions as the engine of the network. What a program asks of its host goes through the trait `Env<W>`, where `W` is whatever the host needs besides itself. The host also decides how large memory and tables may be.
- `stellar.machine` runs contracts on it without the official host. It does calls of protocol 20 to 30, each version with its own rules and prices, with every function that the host has: values, storage and lifetimes, contracts that call each other and make new ones, assets, permissions, random numbers, and all of the cryptography. `stellar.host` stays what ledgers are applied with.
- `stellar.curves` has the points and pairings of BLS12-381 and BN254, and `stellar.lattice` checks ML-DSA signatures. Both are for public data only, as they do not take the same time for all numbers.
- `apply-bench both` applies ledgers with the official host and compares every call that the new machine can do. It fails if the two differ anywhere.
- `apply-bench replay` finds out from an archive which network it is from.

## 0.1.0 (2026-12-31)

First release, for Blood 0.0.28 and the versions 0 to 30 of the Stellar protocol.
