# npm publishes through trusted publishing only

**Date:** 2026-12-07
**Status:** accepted

## Context

The 0.47.0 release published every crate and none of the npm packages that were due:
`E404 Not Found - PUT https://registry.npmjs.org/@fiducial%2fadapters`. The
`NPM_TOKEN` secret had expired. A long-lived token is a credential that goes
stale without warning and, while it is still valid, can publish from anywhere.

## Decision

1. **Release publishes with OIDC.** `release.yml` has no `NODE_AUTH_TOKEN`.
   It upgrades npm to 11.x (trusted publishing needs ≥ 11.5.1). `pnpm publish`
   shells out to that npm, which exchanges the job's GitHub identity token for
   a per-package publish token and attaches provenance.
2. **Every package in the `@fiducial` npm org trusts exactly one publisher:**
   `AleksaZCodes/fiducial`, workflow `release.yml`, no environment.
3. **Every package is set to "require 2FA and disallow tokens"**
   (`npm access set mfa=publish`). A person publishing needs 2FA, and no
   token of any kind can publish. Trusted publishing is unaffected.

`scripts/npm-trust.sh` applies 2 and 3 to every package the npm org owns. It
is idempotent and has a `--dry-run` mode. It reads the org's package list, not
`packages/*`, so a package published outside this repo is covered too. It
never revokes an existing trust config that differs from the one above. It
reports that config and fails instead.

## Consequences

- No npm secret to rotate. `NPM_TOKEN` can be deleted from the repository's
  secrets.
- **A renamed workflow file breaks npm publishing.** Rename `release.yml`
  only together with every package's trust config (rerun the script after
  editing `WORKFLOW`, with the old configs revoked first).
- **A new package's first version is published by hand**, with 2FA: npm
  accepts a trust config only for a package that already exists. Then run the
  script, and the package publishes from CI from its second version on.
- A missing trust config fails as `E404` on `PUT`, which is what the expired
  token looked like. Check the package's npm settings first.
- The script needs npm ≥ 11.15.0 (`npm trust`). It runs it through npx when the local npm is
  older. It also needs a 2FA-enabled account, and a real terminal, because npm only prompts for
  2FA on a TTY.
