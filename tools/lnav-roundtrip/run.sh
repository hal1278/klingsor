#!/bin/sh
# Decodes generated LNAV frames with MRTKLIB and compares them with their RINEX records.
#
# Usage: tools/lnav-roundtrip/run.sh [MRTKLIB git checkout]
# Without a checkout, the pinned commit is fetched into the user cache once.
set -eu

tool_dir=$(cd "$(dirname "$0")" && pwd)
. "$tool_dir/../mrtklib.sh"
mrtklib_setup "$@"

build_rinex_tool lnav_roundtrip "$data/mrtk_rcvraw.c"

# One day of broadcast records of all GPS and QZSS satellites, shipped with MRTKLIB.
gzip -dc "$mrtklib/tests/data/rinex4/BRD400DLR_S_20260680000_01D_MN.rnx.gz" \
    >"$build_dir/BRD400DLR_S_20260680000_01D_MN.rnx"

for nav in "$tool_dir/field_limits.rnx" \
    "$tool_dir/../../crates/klingsor-rinex/tests/fixtures/rinex_nav_304.rnx" \
    "$build_dir/BRD400DLR_S_20260680000_01D_MN.rnx"; do
    echo "== $(basename "$nav")"
    cargo run -q --manifest-path "$tool_dir/../../Cargo.toml" -p klingsor-rinex \
        --example lnav_frames -- "$nav" >"$build_dir/frames.csv"
    "$build_dir/lnav_roundtrip" "$nav" <"$build_dir/frames.csv"
done
