# MRTKLIB checkout and build steps shared by the tools; source it with `tool_dir` set.
#
# mrtklib_setup [checkout]: sets `mrtklib`, `commit`, `version`, and a temporary `build_dir`.
# Without a checkout, the pinned commit is fetched into the user cache once.

url=https://github.com/h-shiono/MRTKLIB
commit=62f07aa00a3023f91c3a0268ce3be593752fab34
# A shallow fetch has no tags, so the version string is pinned with the commit.
version=v0.7.20-2-g62f07aa0

mrtklib_setup() {
    if [ $# -gt 0 ]; then
        mrtklib=$1
    else
        mrtklib=${XDG_CACHE_HOME:-$HOME/.cache}/klingsor/mrtklib-$commit
        if [ ! -e "$mrtklib/.git" ] ||
            [ "$(git -C "$mrtklib" rev-parse --verify -q HEAD)" != "$commit" ]; then
            git init -q "$mrtklib"
            git -C "$mrtklib" fetch -q --depth 1 "$url" "$commit"
            git -C "$mrtklib" checkout -q --detach "$commit"
        fi
    fi

    build_dir=$(mktemp -d)
    trap 'rm -rf "$build_dir"' EXIT

    status=$(git -C "$mrtklib" status --porcelain)
    if [ -n "$status" ]; then
        echo "error: MRTKLIB checkout has uncommitted changes: $mrtklib" >&2
        exit 1
    fi
    head=$(git -C "$mrtklib" rev-parse HEAD)
    if [ "$head" != "$commit" ]; then
        echo "error: MRTKLIB checkout is at $head, expected $commit: $mrtklib" >&2
        exit 1
    fi

    core=$mrtklib/src/core
    data=$mrtklib/src/data

    mkdir -p "$build_dir/include/mrtklib"
    # Numeric zeros are placeholders unused by the compiled MRTKLIB subset.
    cat >"$build_dir/include/mrtklib/mrtk_version.h" <<EOF
#ifndef MRTK_VERSION_H
#define MRTK_VERSION_H
#define MRTKLIB_VERSION_MAJOR 0
#define MRTKLIB_VERSION_MINOR 0
#define MRTKLIB_VERSION_PATCH 0
#define MRTKLIB_VERSION_STRING "$version"
#define MRTKLIB_SOFTNAME "MRTKLIB"
#endif
EOF
}

# Builds a tool that reads RINEX with MRTKLIB, plus any extra MRTKLIB sources.
# Discarding unused sections drops the dependencies of functions no tool calls.
build_rinex_tool() {
    tool=$1
    shift
    cc -O2 -DENAGLO -DENAGAL -DENAQZS -DENACMP -DENAIRN -DNFREQ=5 -DNEXOBS=5 \
        -ffunction-sections -Wl,--gc-sections \
        -I"$build_dir/include" -I"$mrtklib/include" -o "$build_dir/$tool" \
        "$tool_dir/$tool.c" "$@" \
        "$data/mrtk_rinex.c" "$data/mrtk_obs.c" "$data/mrtk_nav.c" \
        "$core/mrtk_bits.c" "$core/mrtk_coords.c" "$core/mrtk_mat.c" \
        "$core/mrtk_sys.c" "$core/mrtk_time.c" "$core/mrtk_trace.c" -lm
}
