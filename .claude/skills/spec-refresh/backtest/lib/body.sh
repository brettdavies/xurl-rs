#!/usr/bin/env bash
# Regenerate a case's refresh PR body with this checkout's scripts, as the spec-drift workflow writes it.
#
# Usage: lib/body.sh <repo> <base> <squash> <vendor-path> <out-dir>
#
# Writes into <out-dir>: old.json (the base's vendored spec), new.json (the squash's), drift.md, covered.md, and
# body.md. The drift and covered scripts read build.rs and endpoint-decisions.json beside themselves, so they run from a
# scratch tree that holds this checkout's scripts with the base's two files, and the body is the template block of
# scripts/open-spec-refresh-pr.sh run with the case's values.
set -euo pipefail

repo="$1" base="$2" squash="$3" vendor="$4" out="$5"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../../.." && pwd)"
mkdir -p "${out}"
out="$(cd "${out}" && pwd)"
scratch="$(mktemp -d)"
trap 'trash "${scratch}" 2>/dev/null || rm -r -- "${scratch}"' EXIT

git -C "${repo}" show "${base}:${vendor}" >"${out}/old.json"
git -C "${repo}" show "${squash}:${vendor}" >"${out}/new.json"

mkdir -p "${scratch}/scripts" "${scratch}/crates/xdk"
cp "${here}/scripts/diff-x-openapi-spec.sh" "${here}/scripts/endpoint-decisions.sh" "${scratch}/scripts/"
for path in crates/xdk/build.rs build.rs; do
  if git -C "${repo}" show "${base}:${path}" >"${scratch}/crates/xdk/build.rs" 2>/dev/null; then break; fi
  : >"${scratch}/crates/xdk/build.rs"
done
if ! git -C "${repo}" show "${base}:endpoint-decisions.json" >"${scratch}/endpoint-decisions.json" 2>/dev/null; then
  printf '{"decisions":[]}\n' >"${scratch}/endpoint-decisions.json"
fi

mkdir -p "${scratch}/$(dirname "${vendor}")"
cp "${out}/old.json" "${scratch}/${vendor}"
url="https://api.x.com/2/openapi.json"
(cd "${scratch}" && scripts/diff-x-openapi-spec.sh "${vendor}" "${out}/new.json" "${url}") >"${out}/drift.md"
(cd "${scratch}" && scripts/endpoint-decisions.sh covered "${vendor}" "${out}/new.json") >"${out}/covered.md"

block="$(awk '/^pr_body=/{found=1; next} found && /^\{$/{inside=1; next} inside && /^\} > "\$\{pr_body\}"$/{exit} inside{print}' \
  "${here}/scripts/open-spec-refresh-pr.sh")"
if [ -z "${block}" ]; then
  echo "body.sh: no body template block in scripts/open-spec-refresh-pr.sh" >&2
  exit 2
fi

body_marker='<!-- spec-drift-runbook -->'
upstream_version="$(jq -r '.info.version' "${out}/new.json")"
# shellcheck disable=SC2016 # backticks are literal markdown
changed_files="$(git -C "${repo}" diff --name-only "${base}" "${squash}" -- "$(dirname "${vendor}")" | sed 's/^/- `/; s/$/`/')"
body_dev="${out}/drift.md"
decisions_dev="${out}/covered.md"
GITHUB_SERVER_URL="https://github.com" GITHUB_REPOSITORY="brettdavies/xurl-rs" GITHUB_RUN_ID="0"
export body_marker upstream_version changed_files body_dev decisions_dev GITHUB_SERVER_URL GITHUB_REPOSITORY GITHUB_RUN_ID
bash -c "set -euo pipefail; { ${block}
}" >"${out}/body.md"
