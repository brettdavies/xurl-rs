#!/usr/bin/env bats
#
# scripts/assemble-x-rates.sh over a saved copy of X's pricing page, and the
# schema the card it writes is held to.

setup() {
  REPO_ROOT="$(cd "$BATS_TEST_DIRNAME/../.." && pwd)"
  ASSEMBLE="$REPO_ROOT/scripts/assemble-x-rates.sh"
  SCHEMA="$REPO_ROOT/pricing/x-api-rates.schema.json"
  PAGE="$BATS_TEST_DIRNAME/fixtures/x-pricing.md"
  T="$BATS_TEST_TMPDIR"
  CARD="$T/card.json"
}

assemble() { "$ASSEMBLE" --as-of "$1" "$2" "$CARD"; }

# A copy of the page, edited by the given sed script.
page_with() {
  sed "$1" "$PAGE" >"$T/page.md"
  ! cmp -s "$PAGE" "$T/page.md"
}

@test "the fixture page yields every priced row and owned endpoint" {
  run assemble 2026-12-12 "$PAGE"
  [ "$status" -eq 0 ]
  [ "$(jq '.reads | length' "$CARD")" -eq 12 ]
  [ "$(jq '.writes | length' "$CARD")" -eq 16 ]
  [ "$(jq '.owned_reads.endpoints | length' "$CARD")" -eq 12 ]
  [ "$(jq -r '.owned_reads.price' "$CARD")" = "0.001" ]
  [ "$(jq -c '.reads[0]' "$CARD")" = '{"row":"Posts: Read","unit":"resource","price":"0.005"}' ]
  [ "$(jq -c '.writes[1]' "$CARD")" = '{"row":"Post: Create (with URL)","unit":"request","price":"0.200"}' ]
  [ "$(jq -r '.format_version, .source, .as_of' "$CARD")" = "1
https://docs.x.com/x-api/getting-started/pricing
2026-12-12" ]
}

@test "owned endpoints are written as spec path templates" {
  assemble 2026-12-12 "$PAGE"
  jq -e '.owned_reads.endpoints | index("/2/users/{id}/bookmarks")' "$CARD"
  jq -e '.owned_reads.endpoints | all(startswith("/2/users/{id}/"))' "$CARD"
}

@test "a webhook event price is not a row" {
  assemble 2026-12-12 "$PAGE"
  run jq -e '[.reads[], .writes[]] | any(.row | test("post\\.create|news"))' "$CARD"
  [ "$status" -eq 1 ]
}

@test "the same page yields the same bytes and keeps as_of" {
  assemble 2026-12-12 "$PAGE"
  cp "$CARD" "$T/first.json"
  run assemble 2027-03-03 "$PAGE"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  cmp "$T/first.json" "$CARD"
}

@test "reordered rows and endpoints keep the card's bytes and as_of" {
  assemble 2026-12-12 "$PAGE"
  cp "$CARD" "$T/first.json"
  page_with '/^| \*\*Posts: Read\*\*/{h;d};/^| \*\*User: Read\*\*/G;/users\/{id}\/tweets`/{h;d};/users\/{id}\/mentions`/G'
  run assemble 2027-03-03 "$T/page.md"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  cmp "$T/first.json" "$CARD"
}

@test "a changed price is written, dated, and reported" {
  assemble 2026-12-12 "$PAGE"
  page_with 's/\(\*\*Posts: Read\*\* | \\\$\)0\.005/\10.006/'
  run assemble 2027-03-03 "$T/page.md"
  [ "$status" -eq 0 ]
  [ "$output" = 'repriced: Posts: Read $0.005 -> $0.006' ]
  [ "$(jq -r '.reads[0].price, .as_of' "$CARD")" = "0.006
2027-03-03" ]
}

@test "added, removed, and renamed rows and owned endpoints are each reported" {
  assemble 2026-12-12 "$PAGE"
  page_with 's/\*\*Trends\*\*/**Trends: Read**/;/users\/{id}\/pinned_lists/d'
  run assemble 2027-03-03 "$T/page.md"
  [ "$status" -eq 0 ]
  [ "$output" = 'added: Trends: Read $0.010
removed: Trends
owned-endpoint-removed: /2/users/{id}/pinned_lists' ]
}

@test "a changed owned price is reported" {
  assemble 2026-12-12 "$PAGE"
  page_with 's/\\\$0\.001 per resource\*\*/\\$0.002 per resource**/'
  run assemble 2027-03-03 "$T/page.md"
  [ "$status" -eq 0 ]
  [ "$output" = 'owned-price: $0.001 -> $0.002' ]
}

@test "a page without a table is refused and nothing is written" {
  page_with '/^### Write operations$/,/^### Webhook events$/{/^### Webhook events$/!d}'
  run assemble 2026-12-12 "$T/page.md"
  [ "$status" -eq 1 ]
  [ "$output" = "assemble-x-rates: no \"Write operations\" table in $T/page.md: the page layout changed; update the parser and scripts/tests/fixtures/x-pricing.md" ]
  [ ! -e "$CARD" ]
}

@test "a refused page leaves the previous card in place" {
  assemble 2026-12-12 "$PAGE"
  cp "$CARD" "$T/first.json"
  page_with '/priced at/d'
  run assemble 2027-03-03 "$T/page.md"
  [ "$status" -eq 1 ]
  [[ $output == *"Owned Reads"* ]]
  cmp "$T/first.json" "$CARD"
  [ "$(ls "$T" | grep -c '^card.json')" -eq 1 ]
}

@test "a price that is not a dollar amount is refused by row" {
  page_with 's/\(\*\*Posts: Read\*\* | \).*|$/\1Contact sales |/'
  run assemble 2026-12-12 "$T/page.md"
  [ "$status" -eq 1 ]
  [[ $output == *'"Posts: Read"'* ]]
  [ ! -e "$CARD" ]
}

@test "a row that appears twice is refused" {
  page_with 's/\*\*User: Read\*\*/**Posts: Read**/'
  run assemble 2026-12-12 "$T/page.md"
  [ "$status" -eq 1 ]
  [[ $output == *'"Posts: Read" appears twice'* ]]
}

@test "an owned endpoint that appears twice is refused" {
  page_with '/users\/{id}\/bookmarks`/p'
  run assemble 2026-12-12 "$T/page.md"
  [ "$status" -eq 1 ]
  [[ $output == *'"/2/users/{id}/bookmarks" appears twice'* ]]
  [ ! -e "$CARD" ]
}

@test "an owned endpoint that is not a GET path is refused" {
  page_with 's/`GET \/2\/users\/{id}\/tweets`/`POST \/2\/users\/{id}\/tweets`/'
  run assemble 2026-12-12 "$T/page.md"
  [ "$status" -eq 1 ]
  [[ $output == *'POST /2/users/{id}/tweets'* ]]
}

@test "--help prints the usage and a wrong argument count exits 2" {
  run "$ASSEMBLE" --help
  [ "$status" -eq 0 ]
  [[ $output == *"<pricing-page.md> <card.json>"* ]]
  run "$ASSEMBLE" "$PAGE"
  [ "$status" -eq 2 ]
  run "$ASSEMBLE" --as-of today "$PAGE" "$CARD"
  [ "$status" -eq 2 ]
}

@test "the card from the fixture page validates against the schema" {
  assemble 2026-12-12 "$PAGE"
  run check-jsonschema --schemafile "$SCHEMA" "$CARD"
  [ "$status" -eq 0 ]
}

@test "the committed card validates against the schema" {
  run check-jsonschema --schemafile "$SCHEMA" "$REPO_ROOT/pricing/x-api-rates.json"
  [ "$status" -eq 0 ]
}

@test "the schema refuses an unknown key and a price that is not a decimal string" {
  assemble 2026-12-12 "$PAGE"
  check-jsonschema --schemafile "$SCHEMA" "$CARD"
  for edit in '.extra = 1' '.reads[0].extra = 1' '.owned_reads.extra = 1' \
    '.reads[0].price = 0.005' '.writes[0].price = "$0.015"' '.format_version = 2'; do
    jq "$edit" "$CARD" >"$T/bad.json"
    run check-jsonschema --schemafile "$SCHEMA" "$T/bad.json"
    [ "$status" -eq 1 ] || {
      echo "schema accepted: $edit"
      return 1
    }
  done
}
