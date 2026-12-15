#!/usr/bin/env bash
# Regenerates crates/model/src/emoji/keywords.txt, the English CLDR annotations the emoji picker
# searches besides each emoji's name: one line per emoji, its glyph without U+FE0F, a tab, then its
# keywords split by commas. Skin-tone variants are left out; the picker keys them by the default tone.
# The data is Unicode's (Unicode-3.0), from the cldr-json packages on npm.
#
# Usage: scripts/gen-emoji-keywords.sh [cldr-version]   (default 49.0.0)
# Needs: curl, tar, jq.

set -euo pipefail
cd "$(dirname "$0")/.."
version="${1:-49.0.0}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

for package in cldr-annotations-full cldr-annotations-derived-full; do
    mkdir -p "$work/$package"
    curl -sfL "https://registry.npmjs.org/$package/-/$package-$version.tgz" | tar xz -C "$work/$package"
done

{
    jq -r '.annotations.annotations' "$work/cldr-annotations-full/package/annotations/en/annotations.json"
    jq -r '.annotationsDerived.annotations' \
        "$work/cldr-annotations-derived-full/package/annotationsDerived/en/annotations.json"
} | jq -rs '
    add
    | to_entries[]
    | select(.value.default != null)
    | (.key | gsub("\ufe0f"; "")) as $glyph
    | select([$glyph | explode[] | select(. >= 127995 and . <= 127999)] | length == 0)
    | "\($glyph)\t\(.value.default | map(select(contains("skin tone") | not)) | join(","))"
' | LC_ALL=C sort -u > crates/model/src/emoji/keywords.txt
wc -l crates/model/src/emoji/keywords.txt
