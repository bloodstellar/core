#!/bin/sh
# Builds the consensus code of stellar-core v30.0.0, unchanged, with a recorder
# around it: out/scp-official/tests runs its own tests, and
# out/scp-official/random makes runs of nodes that talk to each other and to
# liars. SCP_TRACE names the file for what happens in them.
# Needs macOS with its command line tools, and git.
set -eu
cd "$(dirname "$0")/../.."

here=$PWD/bench/scp/official
out=$PWD/out/scp-official
core=$(sh bench/core.sh src/scp src/util src/main lib/json lib/util)
mkdir -p "$out/gen/xdr" "$out/gen/xdrpp" "$out/xdrc" "$out/objects"
git -C "$core" submodule update -q --init --depth 1 lib/xdrpp lib/fmt src/protocol-curr/xdr
cd "$out"

if [ ! -x xdrc/xdrc ]; then
  echo '#define XDRPP_WORDS_BIGENDIAN 0' > gen/xdrpp/build_endian.h
  printf '#define %s\n' 'PACKAGE "xdrpp"' 'PACKAGE_BUGREPORT ""' 'PACKAGE_VERSION "0"' \
    'CPP_COMMAND "clang -E -xc"' > gen/xdrpp/config.h
  tool=$core/lib/xdrpp/xdrc
  bison -d -o xdrc/parse.cc "$tool/parse.yy"
  flex -o xdrc/scan.cc "$tool/scan.ll"
  clang++ -std=c++20 -O1 -w -I"$core/lib/xdrpp" -Igen -Ixdrc -Dregister= -o xdrc/xdrc \
    "$tool/xdrc.cc" "$tool/gen_hh.cc" "$tool/gen_server.cc" xdrc/parse.cc xdrc/scan.cc
fi
for name in types SCP; do
  xdrc/xdrc -hh -o "gen/xdr/Stellar-$name.h" "$core/src/protocol-curr/xdr/Stellar-$name.x"
done

python3 "$here/patch_tests.py" "$core/src/scp/test/SCPTests.cpp" SCPTests.cpp
echo '#include "lib/catch.hpp"' > main.cpp
flags="-std=c++20 -w ${OPTIMIZE:--O2} -fno-access-control -Dregister= -DFMT_HEADER_ONLY
  -I$here/stub -I$here -Igen -I$core/src -I$core -I$core/lib/xdrpp -I$core/lib/fmt/include"
build() {
  # shellcheck disable=SC2086
  clang++ $flags $2 -c "$1" -o "objects/$(basename "$1" | sed 's/\.[a-z]*$//').o"
}
pids=
for file in "$core"/src/scp/*.cpp "$core/src/util/numeric.cpp" "$core/lib/json/jsoncpp.cpp" \
  "$core/lib/xdrpp/xdrpp/marshal.cc" "$core/lib/xdrpp/xdrpp/printer.cc" "$here/generate.cpp" \
  SCPTests.cpp "$core/src/scp/test/SCPUnitTests.cpp" "$core/src/scp/test/QuorumSetTests.cpp"; do
  build "$file" "" &
  pids="$pids $!"
done
build main.cpp -DCATCH_CONFIG_MAIN &
for pid in $pids $!; do wait "$pid"; done

cd objects
protocol="BallotProtocol.o LocalNode.o NominationProtocol.o QuorumSetUtils.o SCP.o SCPDriver.o Slot.o
  numeric.o jsoncpp.o marshal.o printer.o"
# shellcheck disable=SC2086
clang++ ${LINK:-} main.o SCPTests.o SCPUnitTests.o QuorumSetTests.o $protocol -o ../tests
# shellcheck disable=SC2086
clang++ ${LINK:-} generate.o $protocol -o ../random
