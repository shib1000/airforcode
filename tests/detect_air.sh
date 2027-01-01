#!/bin/sh
set -eu
base=https://github.com/shib1000/airforcode/releases/download
version=$(target/release/airforcode --version)
version=${version#airforcode }
detect() (
    os=$1
    cpu=$2
    shift 2
    uname() {
        case "$1" in -s) echo "$os" ;; -m) echo "$cpu" ;; *) exit 1 ;; esac
    }
    . ./scripts/detect_air.sh
)

check() {
    expected="$base/v$version/airforcode-v$version-$3.tar.gz"
    [ "$(detect "$1" "$2")" = "$expected" ]
    pinned="$base/v0.1.0/airforcode-v0.1.0-$3.tar.gz"
    [ "$(detect "$1" "$2" --version v0.1.0)" = "$pinned" ]
}

check Darwin arm64 macos-arm64
check Darwin x86_64 macos-x86_64
check Linux x86_64 linux-x86_64
if detect Linux aarch64 2>/dev/null; then exit 1; fi
if detect Linux x86_64 --version '../invalid' 2>/dev/null; then exit 1; fi
if detect Linux x86_64 --install-dir bin 2>/dev/null; then exit 1; fi
echo 'Unix release URL checks passed.'
