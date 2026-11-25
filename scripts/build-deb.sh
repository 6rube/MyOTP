#!/bin/sh
set -eu

project_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$project_dir"
sh scripts/check-release.sh
for tool in cargo rustc dpkg-buildpackage dpkg-checkbuilddeps desktop-file-validate appstreamcli; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        printf 'Missing build tool: %s. See debian/README.md.\n' "$tool" >&2
        exit 1
    fi
done
if [ -n "${CARGO_BUILD_TARGET:-}" ]; then
    printf 'Use a native Debian build environment; unset CARGO_BUILD_TARGET.\n' >&2
    exit 1
fi
dpkg-checkbuilddeps
mkdir -p target/debian
build_dir=$(mktemp -d "$project_dir/target/debian/build.XXXXXX")
for entry in Cargo.toml Cargo.lock build.rs LICENSE README.md CHANGELOG.md src tests data debian scripts; do
    cp -R "$entry" "$build_dir/"
done
cd "$build_dir"
cargo fetch --locked
dpkg-buildpackage --build=binary --no-sign
printf '\nPackages are in %s/target/debian/\n' "$project_dir"
