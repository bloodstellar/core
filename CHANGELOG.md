# Changelog

## Unreleased

- `follow` no longer needs more memory the longer it runs. It forgets what its files have as well every 64 ledgers, which takes less time than one ledger, and begins with 0.2 GB less.
- `follow` no longer stops at a ledger in which one order goes through more than about a hundred offers.
- `follow` tells programs that ask for ledgers out of range so in the words of the official server.
- `stellar.live`, `follow`, `live` and `watch` use the system through the services of Blood alone. In your `package.blood`, take out the `allow_ffi` of `stellar.live` and add `.Fs` to its `caps`. `Feed.open` and `Feed.beside` can now fail, with `std.sys.IoError`.
- `watch` takes names of hosts, not only their addresses.
- The compiled contracts for tests and benchmarks are not in the repository any more. `sh tools/contracts.sh` gets them and checks their hashes.
- `stellar.apply` has `Ledger.forget` in place of `Ledger.emptied`, and `Ledger.foresee` can look at more offers.

## 0.5.0 (2027-01-01)

Still for Blood 0.0.30 and the versions 0 to 30 of the Stellar protocol. To move to it, change the tag in your `package.blood`, then run `blood pkg update`. Code that uses `Node.catch_up` or makes a `Closed` of `stellar.node` has to change, see below.

- `follow` keeps everything that the last 72 ledgers did and tells it with `getLedgers`, as the official server does: results, changes, events, and what contracts reported on the way. Only what a server measures of itself, such as the time that a call took, is left out.
- `Node.watch` of `stellar.node` turns this on for a program of your own. `Closed` has two new fields, `header` and `record`, and `Node.catch_up` gives the ledgers that it closed instead of their number. Code that makes a `Closed` or uses that number has to change.
- `stellar.apply` can write down what contracts report while a ledger closes, with `Ledger.traced`. `Scene`, `Ran` and `Effects` have new fields for it, all with a default.
- `stellar.machine` says why calls fail in more cases, in the words of the official host. `simulateTransaction` of `follow` tells these too.
- `apply-bench records` compares what two servers tell of the same ledgers.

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
