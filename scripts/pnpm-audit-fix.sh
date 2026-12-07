#!/usr/bin/env bash

set -euo pipefail

SCRIPTS_DIR="$(cd -- "$( dirname -- "${BASH_SOURCE[0]}" )" &> /dev/null && pwd -P)"

. "$SCRIPTS_DIR/configuration.sh"

# Registry mirrors such as Nexus do not implement the npm audit endpoint, so fetch advisories from the public registry,
# while packages are still installed from the configured registry
NPM_AUDIT_REGISTRY="https://registry.npmjs.org/"

while IFS= read -r -d '' lockfile; do
    echo "Fixing $lockfile..."
    cd "$(dirname "$lockfile")"
    # pnpm audit exits with non-zero if vulnerabilities are found, so ignore its exit code, but do fail on pnpm errors
    # such as an unavailable audit endpoint, which would otherwise go unnoticed
    audit_output=$(pnpm audit --fix --registry="$NPM_AUDIT_REGISTRY" 2>&1) || true
    echo "$audit_output"
    if grep --quiet "ERR_PNPM_" <<< "$audit_output"; then
        echo "pnpm audit failed for $lockfile" >&2
        exit 1
    fi
    pnpm install --no-frozen-lockfile
done < <(find "$BASE_DIR" -name pnpm-lock.yaml -not -path '*/node_modules/*' -print0)

cd "$BASE_DIR"

# Create MR if on CI and main
if [[ -n ${CI:-} && -n $(git status --porcelain) && $CI_COMMIT_BRANCH == "$CI_DEFAULT_BRANCH" ]]; then
    exec "$BASE_DIR/deploy/bin/audit-fix-pr.sh" pnpm-audit-fix "Run pnpm audit fix"
fi
