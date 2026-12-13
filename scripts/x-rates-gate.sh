#!/usr/bin/env bash
#
# Decides whether the rate card pull request may merge into main past main's
# review and required checks. It passes only the one file, changed from the one
# branch by the one GitHub App, that is under the size cap and validates against
# the schema. A pass prints the head commit it checked, which the merge is held
# to with `gh pr merge --match-head-commit`.
#
# Usage: scripts/x-rates-gate.sh <pr.json> <card.json> <schema.json> <app-slug>
#   <pr.json>      gh pr view --json author,files,headRefName,headRefOid,headRepository
#   <card.json>    the card as that head commit holds it
#   <schema.json>  the schema as main holds it
#   <app-slug>     the GitHub App whose pull request may merge
# Environment: GITHUB_REPOSITORY, the owner/name the head must be in.
#
# Exit codes: 0 = pass, 1 = refused, 2 = the gate could not decide.
set -euo pipefail

readonly BRANCH=rates/x-api-rates
readonly CARD_PATH=pricing/x-api-rates.json
readonly MAX_BYTES=262144

refuse() {
  printf 'x-rates-gate: refused: %s\n' "$1" >&2
  exit 1
}

fail() {
  printf 'x-rates-gate: %s\n' "$1" >&2
  exit 2
}

[ "$#" -eq 4 ] || fail 'usage: x-rates-gate.sh <pr.json> <card.json> <schema.json> <app-slug>'
pr=$1
card=$2
schema=$3
app=$4
[ -n "${GITHUB_REPOSITORY:-}" ] || fail 'GITHUB_REPOSITORY is not set'
for file in "$pr" "$card" "$schema"; do
  [ -r "$file" ] || fail "cannot read $file"
done
for tool in jq check-jsonschema; do
  command -v "$tool" >/dev/null || fail "$tool is not installed"
done

field() { jq -r "$1" "$pr" 2>/dev/null || fail "$pr is not the JSON of a pull request"; }

branch=$(field '.headRefName // ""')
[ "$branch" = "$BRANCH" ] || refuse "the head branch is \"$branch\", not $BRANCH"
repository=$(field '.headRepository.nameWithOwner // ""')
[ "$repository" = "$GITHUB_REPOSITORY" ] || refuse "the head is in \"$repository\", not $GITHUB_REPOSITORY"
author=$(field '.author.login // ""')
[ "$(field '.author.is_bot')" = true ] && [ "$author" = "app/$app" ] \
  || refuse "the author is \"$author\", not the app/$app"
changed=$(field '[.files[] | "\(.changeType) \(.path)"] | join(", ")')
[ "$changed" = "MODIFIED $CARD_PATH" ] || refuse "the pull request changes \"$changed\", not only MODIFIED $CARD_PATH"
head=$(field '.headRefOid // ""')
[[ $head =~ ^[0-9a-f]{40}$ ]] || fail "$pr names no head commit"

size=$(wc -c <"$card")
[ "$size" -lt "$MAX_BYTES" ] || refuse "the card is $((size)) bytes, not under $MAX_BYTES"
if ! report=$(check-jsonschema --schemafile "$schema" "$card" 2>&1); then
  detail=$(grep -m1 -F '::' <<<"$report" || tail -n 1 <<<"$report")
  refuse "the card does not validate against $schema: ${detail#"${detail%%[![:space:]]*}"}"
fi

printf '%s\n' "$head"
