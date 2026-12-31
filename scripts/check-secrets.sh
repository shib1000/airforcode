#!/usr/bin/env bash
# Linux Actions runners only. Never print matching lines, paths or scanner diagnostics.
set -euo pipefail
umask 077
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

version=8.30.1
sha256=551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb
curl --disable --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
  --retry 2 --max-time 60 "https://github.com/gitleaks/gitleaks/releases/download/v$version/gitleaks_${version}_linux_x64.tar.gz" \
  --output "$work/archive"
echo "$sha256  $work/archive" | sha256sum --check --strict --status
tar -xzf "$work/archive" -C "$work" gitleaks

# Use built-in rules even when a checkout supplies its own ignores or configuration.
printf '[extend]\nuseDefault = true\n' > "$work/rules.toml"
test "$#" -gt 0
for target in "$@"; do
  if [[ -L "$target" || ! -e "$target" ]]; then
    echo "::error::Expected scan input missing or linked."
    exit 1
  fi
  status=0
  env -i PATH="$PATH" HOME="$work" "$work/gitleaks" dir --config "$work/rules.toml" \
    --gitleaks-ignore-path "$work" --ignore-gitleaks-allow --redact=100 \
    --no-banner --no-color --exit-code 42 -- "$target" >/dev/null 2>&1 || status=$?
  case "$status" in
    0) ;;
    42) echo "::error::Possible credential detected. Inspect locally with Gitleaks. Output withheld."; exit 1 ;;
    *) echo "::error::Secret check failed. Output withheld."; exit 1 ;;
  esac
done
echo "Secret check passed."
