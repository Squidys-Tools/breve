#!/usr/bin/env bash
# Signs a release's checksums for Breve's updater (src/update/signature.rs): writes
# SHA256SUMS.sig beside them, and fails if packaging/update-key.pem doesn't accept it, so a wrong
# or missing key never reaches a release.
#
# Usage: UPDATE_KEY="$(cat private.pem)" scripts/sign-release.sh <version> <SHA256SUMS> [public.pem]
# The last names another public key to check against, to try this with a test key.
set -euo pipefail

version=$1
sums=$2
public=${3:-"$(dirname "$0")/../packaging/update-key.pem"}

if [[ -z ${UPDATE_KEY:-} ]]; then
  echo "UPDATE_KEY is empty: see 'The update key' in docs/operations/ci.md" >&2
  exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(umask 077 && printf '%s\n' "$UPDATE_KEY" > "$work/key.pem")
{ printf 'breve %s\n' "$version" && cat "$sums"; } > "$work/signed"

openssl pkeyutl -sign -rawin -inkey "$work/key.pem" -in "$work/signed" -out "$sums.sig"
if ! openssl pkeyutl -verify -rawin -pubin -inkey "$public" -in "$work/signed" -sigfile "$sums.sig"; then
  rm -f "$sums.sig"
  echo "$public is not the public half of UPDATE_KEY" >&2
  exit 1
fi
