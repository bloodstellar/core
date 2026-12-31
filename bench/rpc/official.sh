#!/bin/sh
# Builds out/official-rpc, the official server without stellar-core, and
# out/load, which asks a server questions as fast as it answers.
# Needs git, jq, Go and Rust.
set -eu
cd "$(dirname "$0")/../.."

source=out/stellar-rpc
[ -d "$source" ] || git clone -q --depth 1 --branch v30.0.1 https://github.com/stellar/stellar-rpc "$source"
make -C "$source" build-libs
mkdir -p "$source/cmd/stellar-rpc/files"
cp bench/rpc/official.go "$source/cmd/stellar-rpc/files/main.go"
# the version of its go.mod, as newer ones refuse to link the Rust libraries
GOTOOLCHAIN=go1.26.0 go build -C "$source" -o ../official-rpc ./cmd/stellar-rpc/files
go build -o out/load bench/rpc/load.go
