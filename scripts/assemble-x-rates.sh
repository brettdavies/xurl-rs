#!/usr/bin/env bash
#
# Assembles the X API rate card from the markdown of X's pricing page. It reads
# the tables under "Read operations" and "Write operations", and the price and
# endpoint table under "Owned Reads". A table it cannot read in full writes
# nothing, so a page redesign leaves the last good card in place.
#
# Exit codes: 0 = the card is written, 1 = the page or the existing card was
# refused, named in one line, 2 = usage.
set -euo pipefail
export LC_ALL=C

readonly SOURCE_URL="https://docs.x.com/x-api/getting-started/pricing"

usage() {
  cat <<'EOF'
Assemble the X API rate card from a saved copy of X's pricing page.

Usage: scripts/assemble-x-rates.sh [--as-of YYYY-MM-DD] <pricing-page.md> <card.json>

The card already at <card.json> supplies as_of when its rows match the page's,
so the same page always yields the same bytes. When the rows differ, each
difference prints on stdout as one line.

Options:
  --as-of DATE   The as_of a changed card takes (default: today in UTC).
  -h, --help     Print this help.

The page is https://docs.x.com/x-api/getting-started/pricing.md

Exit codes: 0 = written, 1 = refused (one line says why), 2 = usage.
EOF
}

usage_error() {
  printf 'assemble-x-rates: %s; run scripts/assemble-x-rates.sh --help\n' "$1" >&2
  exit 2
}

die() {
  printf 'assemble-x-rates: %s\n' "$1" >&2
  exit 1
}

as_of=''
args=()
while [ "$#" -gt 0 ]; do
  case "$1" in
    --as-of)
      [ "$#" -ge 2 ] || usage_error '--as-of needs a date'
      as_of=$2
      shift 2
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    -*) usage_error "unknown option '$1'" ;;
    *)
      args+=("$1")
      shift
      ;;
  esac
done
[ "${#args[@]}" -eq 2 ] || usage_error 'expected <pricing-page.md> <card.json>'
[[ -z $as_of || $as_of =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || usage_error "--as-of '$as_of' is not YYYY-MM-DD"
page=${args[0]}
card=${args[1]}
[ -r "$page" ] || die "cannot read $page"
command -v jq >/dev/null || die 'jq is not installed; install it and run again'

readonly LAYOUT="the page layout changed; update the parser and scripts/tests/fixtures/x-pricing.md"

trim() {
  local value=$1
  value=${value#"${value%%[![:space:]]*}"}
  printf '%s' "${value%"${value##*[![:space:]]}"}"
}

reads='' writes='' endpoints='' names=$'\n' owned_price=''
section='' header=''
price_re='^\$([0-9]+(\.[0-9]{1,6})?) per (resource|request)$'
owned_re='priced at \*\*\$([0-9]+(\.[0-9]{1,6})?) per resource\*\*'
endpoint_re='^GET (/2/[A-Za-z0-9_/{}]+)$'

while IFS= read -r line || [ -n "$line" ]; do
  line=${line%$'\r'}
  # The page escapes each dollar sign as \$.
  line=${line//\\\$/\$}
  if [[ $line =~ ^#+[[:space:]]+(.*)$ ]]; then
    case "${BASH_REMATCH[1]}" in
      'Read operations') section=reads header='Resource|Unit cost' ;;
      'Write operations') section=writes header='Action|Unit cost' ;;
      'Owned Reads') section=owned header='Endpoint|Description' ;;
      *) section='' ;;
    esac
    continue
  fi
  [ -n "$section" ] || continue
  if [ "$section" = owned ] && [[ $line =~ $owned_re ]]; then
    owned_price=${BASH_REMATCH[1]}
  fi
  [[ $line == '|'* ]] || continue
  [[ $line =~ ^\|[[:space:]:|-]+$ ]] && continue

  row=${line#|}
  row=${row%|}
  IFS='|' read -r first second rest <<<"$row"
  first=$(trim "$first")
  second=$(trim "$second")
  if [ -n "$header" ]; then
    [ "$first|$second$rest" = "$header" ] || die "the table under \"$section\" in $page has other columns than $header: $LAYOUT"
    header=''
    continue
  fi

  if [ "$section" = owned ]; then
    endpoint=${first//\`/}
    [[ $endpoint =~ $endpoint_re ]] || die "Owned Reads row \"$endpoint\" in $page is not a GET spec path: $LAYOUT"
    path=${BASH_REMATCH[1]}
    [[ $'\n'"$endpoints" != *$'\n'"$path"$'\n'* ]] || die "Owned Reads endpoint \"$path\" appears twice in $page: $LAYOUT"
    endpoints+="$path"$'\n'
    continue
  fi

  name=${first#\*\*}
  name=${name%\*\*}
  [[ $name =~ ^[[:graph:]]([[:print:]]{0,78}[[:graph:]])?$ ]] || die "a row name in $page is empty, too long, or not ASCII: \"$name\": $LAYOUT"
  [ -z "$rest" ] && [[ $second =~ $price_re ]] || die "row \"$name\" in $page has no \"\$<amount> per resource|request\" price: \"$second\": $LAYOUT"
  [[ $names != *$'\n'"$name"$'\n'* ]] || die "row \"$name\" appears twice in $page: $LAYOUT"
  names+="$name"$'\n'
  entry="$name"$'\t'"${BASH_REMATCH[3]}"$'\t'"${BASH_REMATCH[1]}"$'\n'
  if [ "$section" = reads ]; then reads+=$entry; else writes+=$entry; fi
done <"$page"

[ -n "$reads" ] || die "no \"Read operations\" table in $page: $LAYOUT"
[ -n "$writes" ] || die "no \"Write operations\" table in $page: $LAYOUT"
[ -n "$owned_price" ] || die "no Owned Reads price per resource in $page: $LAYOUT"
[ -n "$endpoints" ] || die "no \"Owned Reads\" endpoint table in $page: $LAYOUT"

rows_json() {
  printf '%s' "$1" | jq -Rn '[inputs | split("\t") | {row: .[0], unit: .[1], price: .[2]}]'
}

rows=$(jq -n \
  --argjson reads "$(rows_json "$reads")" \
  --argjson writes "$(rows_json "$writes")" \
  --arg owned_price "$owned_price" \
  --argjson endpoints "$(printf '%s' "$endpoints" | jq -Rn '[inputs]')" \
  '{reads: $reads, writes: $writes, owned_reads: {price: $owned_price, endpoints: $endpoints}}')

previous=''
if [ -e "$card" ]; then
  previous=$(jq -ce '{as_of, rows: {reads, writes, owned_reads}} | select(.as_of and .rows.reads and .rows.writes and .rows.owned_reads)' "$card" 2>/dev/null) \
    || die "$card is not a rate card; move it away or name another path"
fi

changes=''
if [ -n "$previous" ]; then
  changes=$(jq -rn --argjson previous "$previous" --argjson rows "$rows" '
    def prices: [.reads[], .writes[]] | map({key: .row, value: {unit, price}}) | from_entries;
    ($previous.rows | prices) as $old | ($rows | prices) as $new
    | $previous.rows.owned_reads as $old_owned | $rows.owned_reads as $new_owned
    | ($new | keys_unsorted[] | select($old[.] == null) | "added: \(.) $\($new[.].price)"),
      ($old | keys_unsorted[] | select($new[.] == null) | "removed: \(.)"),
      ($old | keys_unsorted[] | select($new[.] != null and $new[.] != $old[.])
        | "repriced: \(.) $\($old[.].price) -> $\($new[.].price)"),
      (select($old_owned.price != $new_owned.price) | "owned-price: $\($old_owned.price) -> $\($new_owned.price)"),
      (($new_owned.endpoints - $old_owned.endpoints)[] | "owned-endpoint-added: \(.)"),
      (($old_owned.endpoints - $new_owned.endpoints)[] | "owned-endpoint-removed: \(.)")')
  # A page that only reorders its tables prices nothing differently, so the card
  # keeps its own order and date.
  if jq -e --argjson rows "$rows" '
    def unordered: .reads |= sort_by(.row) | .writes |= sort_by(.row) | .owned_reads.endpoints |= sort;
    (.rows | unordered) == ($rows | unordered)' <<<"$previous" >/dev/null; then
    as_of=$(jq -r .as_of <<<"$previous")
    rows=$(jq -c .rows <<<"$previous")
  fi
fi
[ -n "$as_of" ] || as_of=$(date -u +%F)

tmp=$(mktemp "$card.XXXXXX")
trap 'rm -f "$tmp"' EXIT
jq -n --arg source "$SOURCE_URL" --arg as_of "$as_of" --argjson rows "$rows" \
  '{format_version: 1, source: $source, as_of: $as_of} + $rows' >"$tmp"
chmod 644 "$tmp"
mv "$tmp" "$card"
if [ -n "$changes" ]; then
  printf '%s\n' "$changes"
fi
