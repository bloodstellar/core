#!/bin/sh
# Builds the two libraries that contracts run with into target/release. Each needs a build of its
# own: in a common one, both would get hosts that count the work of a call in another way than the
# network does.
set -eu
cd "$(dirname "$0")"
for part in run trial; do
  cargo build --release --manifest-path "$part/Cargo.toml" --target-dir target
done
