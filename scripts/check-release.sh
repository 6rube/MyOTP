#!/bin/sh
set -eu

project_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$project_dir"

cargo_version=$(awk '
    /^\[package\]$/ { package = 1; next }
    /^\[/ { package = 0 }
    package && /^version = / { gsub(/"/, "", $3); print $3; exit }
' Cargo.toml)
lock_version=$(awk '
    /^name = "myotp"$/ { package = 1; next }
    package && /^version = / { gsub(/"/, "", $3); print $3; exit }
' Cargo.lock)
debian_version=$(sed -n '1s/^myotp (\([^)]*\)).*/\1/p' debian/changelog)
appstream_version=$(sed -n 's/.*<release version="\([^"]*\)".*/\1/p' data/io.github._6rube.MyOTP.metainfo.xml | head -n 1)
appstream_date=$(sed -n 's/.*<release version="[^"]*" date="\([^"]*\)".*/\1/p' data/io.github._6rube.MyOTP.metainfo.xml | head -n 1)

if ! printf '%s\n' "$cargo_version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
    printf 'Expected a stable MAJOR.MINOR.PATCH version in Cargo.toml.\n' >&2
    exit 1
fi
if [ "$cargo_version" != "$lock_version" ] ||
   [ "$cargo_version" != "${debian_version%-*}" ] ||
   [ "$cargo_version" != "$appstream_version" ]; then
    printf 'Release version mismatch: Cargo=%s, lockfile=%s, Debian=%s, AppStream=%s\n' \
        "$cargo_version" "$lock_version" "$debian_version" "$appstream_version" >&2
    exit 1
fi
if ! grep -Fqx "## $cargo_version - $appstream_date" CHANGELOG.md; then
    printf 'CHANGELOG.md must include the latest AppStream release version and date.\n' >&2
    exit 1
fi
if [ "$#" -gt 0 ] && [ "${1#v}" != "$cargo_version" ]; then
    printf 'Tag %s does not match release version %s.\n' "$1" "$cargo_version" >&2
    exit 1
fi
printf 'Release versions agree: %s (Debian %s).\n' "$cargo_version" "$debian_version"
