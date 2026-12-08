#!/usr/bin/env bash
set -euo pipefail

dir=${1:?usage: ./fetch-captures.sh <dir>}
mkdir -p "$dir"

for platform in android ios; do
  archive=qt/quality-time/a11y-captures/e2e-$platform.zip
  mc cp "$archive" "$platform.zip"
  commit=$(mc stat "$archive" | awk 'BEGIN { FS=": " } /^  X-Amz-Meta-Git-Commit-Sha/ { print $2 }')
  echo "$platform captures come from commit ${commit:-unknown}"
  unzip -q -o -j "$platform.zip" -x '._*' '.DS_Store' -d "$dir"
done
