<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/bloodstellar/.github/main/brand/logo-dark.svg">
    <img alt="Blood Stellar" src="https://raw.githubusercontent.com/bloodstellar/.github/main/brand/logo.svg" width="420">
  </picture>
</p>

# core

Stellar's protocol in [Blood](https://github.com/anomalyco/blood): reads, checks, applies and serves ledgers, with every operation of every protocol version from 0 to 30.

[![CI](https://github.com/bloodstellar/core/actions/workflows/ci.yml/badge.svg)](https://github.com/bloodstellar/core/actions/workflows/ci.yml)

> [!WARNING]
> This is an experiment on a pre-alpha language, and nobody has audited it. Do not run a validator with it or trust it with money.

To write contracts, see [sdk](https://github.com/bloodstellar/sdk). Everything else is explained in [docs](https://github.com/bloodstellar/docs).

## Packages

| Package | What it does |
|---|---|
| `stellar.xdr` | All 495 types of Stellar's wire format, to decode, encode and skip |
| `stellar.strkey` | Addresses and keys as text |
| `stellar.values` | Values of contracts as JSON |
| `stellar.tx` | Builds, signs and hashes transactions |
| `stellar.ledger` | Finds the contract calls in a ledger without decoding all of it |
| `stellar.state`, `stellar.buckets` | The entries of the ledger, and the bucket list that sums them up |
| `stellar.apply` | Applies transactions and upgrades, and closes ledgers |
| `stellar.host` | Runs contracts in the official Rust host, each protocol version in its own. Only needed to compare with it |
| `stellar.engine` | Runs WebAssembly, and counts its work as the network does |
| `stellar.machine` | Runs contracts without the official host. It does calls of protocol 20 to 30, with every function that contracts can ask for, and finds out what a call needs |
| `stellar.curves` | Points, pairings and scalars of BLS12-381 and BN254, to check public proofs and signatures |
| `stellar.lattice` | Checks ML-DSA signatures |
| `stellar.scp` | The Stellar Consensus Protocol |
| `stellar.overlay` | Handshake and messages between nodes |
| `stellar.live` | Listens to a node as a peer: waiting transactions, votes, and ledgers that the usual validators signed |
| `stellar.node` | Follows a network: closes each new ledger by itself and checks it against the next one |
| `stellar.archive` | Checks files of the history archive |

And four programs: `rpc`, a server for the read side of Stellar's RPC, `follow`, a node that [follows mainnet](#follow-mainnet), `live`, which shows mainnet in a terminal as one of its nodes tells of it, without an RPC server, and `watch`, which listens to the votes of a live node.

To see mainnet, with `q` to leave:

```sh
blood build view.main -o out/live --release --opt 2
out/live
```

## Follow mainnet

`follow` closes every new ledger of mainnet on your computer, seconds after the validators have agreed on it, and checks that the network got the same hash. Programs can ask it for entries of the ledger, try calls, and read everything that the last ledgers did, as they would ask an RPC server. It needs no database and no stellar-core. The first start downloads 4.7 GB. Have 40 GB of disk and 3 GB of memory free.

```sh
blood build follow.main -o out/follow --release --opt 2
out/follow mainnet data/mainnet 8000
curl -s localhost:8000 -H 'Content-Type: application/json' -d '{"jsonrpc":"2.0","id":1,"method":"getLatestLedger"}'
```

It does not vote, cannot send transactions, and keeps only the newest state and the last 72 ledgers. [A node that follows mainnet](https://github.com/bloodstellar/docs/blob/main/core/node.md) has the rest.

## Try it

You need [Blood](https://github.com/anomalyco/blood) 0.0.30, and no Rust. This downloads 230 MB, builds futurenet anew from its first ledger, and compares each of the 602,239 headers with the one that the network has:

```sh
git clone https://github.com/bloodstellar/core && cd core
blood build apply_bench.main -o out/apply-bench --release --opt 2
sh bench/history.sh data/futurenet 602239
out/apply-bench replay data/futurenet
```

## Use it

Add the packages that you want to your `package.blood`, then run `blood pkg lock`:

```blood
Dep {
  name: "stellar.xdr"
  source: .Git { url: "https://github.com/bloodstellar/core.git", tag: "v0.5.0", path: "xdr" }
}
```

## How it is checked

| Compared with | What | Result |
|---|---|---|
| Public networks | Hashes of more than 1,767,000 ledger headers on futurenet, testnet and mainnet | all the same |
| stellar-core 30.0.0 | 3,026 made-up networks that go through all versions, with 3,003,417 transactions | all the same |
| Mainnet, single ledgers | 52,709 contract calls in versions 20 to 30: results, events and changes | the same, two of them but for rent. Another 8,390 cannot be judged, as what they read is not shown any more |
| The consensus code of stellar-core | 600,000 recorded runs | all the same |
| The official contract host of protocol 30 | 2,160,000 made-up cases in `stellar.machine`, half of them with contracts that call and make each other, assets and accounts that sign. Each runs up to seven times, all but the first with less to spend, which makes 15,000,000 calls: errors, instructions and memory, and for the 4% that end well also results, changes and rent | all the same |
| The hosts of protocol 20 to 29 | Between 2,037,129 and 2,107,332 calls of `stellar.machine` for each version, made up in the same way | all the same |
| The host of protocol 30, on mainnet | 158,762 calls of 2,520 ledgers in protocol 30, spread over five weeks | the same, 21 of them but for rent. Another 29,865 cannot be judged, as what they read is not shown any more |
| The hosts of protocol 20 to 29, on mainnet | 69,882 calls that could be judged. Only 17 of them are of version 20 and 45 of version 21, as few contracts ran then | the same |
| The WebAssembly engine of the official host | 2,000,000 made-up files in `stellar.engine` | all the same |
| Mainnet, live | 1,414 ledgers that `follow` closed as they came, in its first hours | all the same |
| A public server, live | All that `follow` tells of 68 ledgers with 14,746 transactions | the same, but for what a server measures of itself |
| stellar-rpc 30.0.1 | Answers on 256 recent ledgers and eight older periods | the same bytes |

[How it is checked](https://github.com/bloodstellar/docs/blob/main/core/verification.md) tells what each of these covers, what it does not, and how to repeat it. Measurements against Rust and Go are in [benchmarks](https://github.com/bloodstellar/docs/blob/main/core/benchmarks.md).

## Versions

| Release | Blood | Stellar protocol | Compared with |
|---|---|---|---|
| 0.5.0 | 0.0.30 | 0 to 30 | stellar-core 30.0.0, stellar-rpc 30.0.1, the contract hosts of protocol 20 to 30 |
| 0.4.0 | 0.0.30 | 0 to 30 | stellar-core 30.0.0, stellar-rpc 30.0.1, the contract hosts of protocol 20 to 30 |
| 0.3.0 | 0.0.30 | 0 to 30 | stellar-core 30.0.0, stellar-rpc 30.0.1, the contract hosts of protocol 20 to 30 |
| 0.2.0 | 0.0.30 | 0 to 30 | stellar-core 30.0.0, stellar-rpc 30.0.1, the contract hosts of protocol 20 to 30 |
| 0.1.0 | 0.0.28 | 0 to 30 | stellar-core 30.0.0, stellar-rpc 30.0.1 |

Until 1.0, a new minor version may break code that uses it. [Versions](https://github.com/bloodstellar/docs/blob/main/versions.md) has the rules.

## Contributing

Read [CONTRIBUTING](https://github.com/bloodstellar/.github/blob/main/CONTRIBUTING.md). Report security problems [in private](https://github.com/bloodstellar/core/security/advisories/new).

## License

[Apache 2.0](LICENSE). Blood Stellar is an independent project. It is not affiliated with or endorsed by the Stellar Development Foundation or the makers of Blood.
