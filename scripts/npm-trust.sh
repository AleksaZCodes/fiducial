#!/usr/bin/env bash
# Put every package in the @fiducial npm org on trusted publishing, and lock
# token publishing out.
#
#   scripts/npm-trust.sh            configure every package (idempotent)
#   scripts/npm-trust.sh --dry-run  say what it would do, change nothing
#
# For each package the npm org owns:
#
#   1. `npm trust github` — the Release workflow (release.yml in this repo) is
#      the package's trusted publisher, so CI publishes with a short-lived OIDC
#      token and provenance, never a stored NPM_TOKEN.
#   2. `npm access set mfa=publish` — "Require two-factor authentication and
#      disallow tokens". A person publishing needs 2FA; no token of any kind,
#      automation or granular, can publish. Trusted publishing is unaffected:
#      it is the only remaining non-interactive way in.
#
# The package list comes from the npm org, not from packages/*, so a package
# published by hand outside this repo is covered too.
#
# Requirements (npm's, not this script's):
#   - npm >= 11.15.0 for `npm trust`; run through npx below if older.
#   - 2FA enabled on the npm account, and a login or a granular token WITHOUT
#     "bypass 2FA". The first call asks for 2FA: approve it in the browser and
#     tick "skip two-factor authentication for the next 5 minutes", and the
#     rest run without asking. Run it in a real terminal; npm only prompts on a
#     TTY.
#
# A NEW package cannot be configured here: npm only accepts a trust config for a
# package that exists. Its first version is published by hand with 2FA
# (`pnpm publish --access public` from its directory), then rerun this script.

set -euo pipefail

ORG="fiducial"
REPO="AleksaZCodes/fiducial"
WORKFLOW="release.yml"
DRY_RUN=0
[[ "${1:-}" == "--dry-run" ]] && DRY_RUN=1

# `npm trust` needs npm >= 11.15.0; a runner's bundled npm may be older.
npm_cmd=(npm)
have="$(npm --version)"
if [[ "$(printf '%s\n' "11.15.0" "$have" | sort -V | head -1)" != "11.15.0" ]]; then
  npm_cmd=(npx -y npm@11)
fi

mapfile -t packages < <(
  curl -fsS "https://registry.npmjs.org/-/org/${ORG}/package" |
    node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>Object.keys(JSON.parse(s)).sort().forEach(p=>console.log(p)))'
)
[[ ${#packages[@]} -gt 0 ]] || { echo "no packages found in @${ORG}" >&2; exit 1; }
echo "@${ORG}: ${#packages[@]} packages"

failed=()
for pkg in "${packages[@]}"; do
  echo "── ${pkg}"
  current="$("${npm_cmd[@]}" trust list "$pkg" --json 2>&1 || true)"

  if grep -q "$REPO" <<<"$current" && grep -q "$WORKFLOW" <<<"$current"; then
    echo "   trusted publisher: already ${REPO} / ${WORKFLOW}"
  elif grep -q '"id"' <<<"$current"; then
    # npm allows one config per package. Never revoke one silently: it may be
    # deliberate, and revoking it could stop a working pipeline.
    echo "   trusted publisher: a DIFFERENT config exists, left alone:" >&2
    echo "$current" | sed 's/^/     /' >&2
    failed+=("$pkg (other trust config)")
    continue
  elif ((DRY_RUN)); then
    echo "   would add trusted publisher ${REPO} / ${WORKFLOW}"
  elif "${npm_cmd[@]}" trust github "$pkg" --repo "$REPO" --file "$WORKFLOW" --allow-publish --yes; then
    echo "   trusted publisher: added"
  else
    failed+=("$pkg (trust)")
    continue
  fi

  if ((DRY_RUN)); then
    echo "   would set mfa=publish (require 2FA, disallow tokens)"
  elif "${npm_cmd[@]}" access set mfa=publish "$pkg"; then
    echo "   publishing: require 2FA, disallow tokens"
  else
    failed+=("$pkg (mfa)")
  fi

  sleep 2 # npm's advice, against rate limiting
done

if ((${#failed[@]})); then
  echo >&2
  echo "not done:" >&2
  printf '  %s\n' "${failed[@]}" >&2
  exit 1
fi
echo "all ${#packages[@]} packages: trusted publishing only, 2FA required"
