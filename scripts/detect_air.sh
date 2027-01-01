#!/bin/sh
# Print the matching GitHub release URL. No downloads or filesystem changes.
set -eu
version='0.3.0'
if [ "$#" -eq 2 ] && [ "$1" = --version ]; then
    version=${2#v}
elif [ "$#" -ne 0 ]; then
    echo 'Usage: sh detect_air.sh [--version 0.x.y]' >&2
    exit 2
fi

case "$version" in *[!0-9.]*) echo 'Invalid version' >&2; exit 2 ;; esac
printf '%s\n' "$version" | grep -Eq '^0\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' ||
    { echo 'Expected a 0.x.y version' >&2; exit 2; }

client="$(uname -s)-$(uname -m)"
case "$client" in
    Darwin-arm64) platform=macos-arm64 ;;
    Darwin-x86_64) platform=macos-x86_64 ;;
    Linux-x86_64) platform=linux-x86_64 ;;
    *) echo "No AIR binary for $client" >&2; exit 2 ;;
esac

printf '%s\n' "https://github.com/shib1000/airforcode/releases/download/v$version/airforcode-v$version-$platform.tar.gz"
