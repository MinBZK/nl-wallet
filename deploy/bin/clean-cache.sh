#!/usr/bin/env bash

set -euo pipefail

usage() {
    >&2 echo "Usage: $(basename "${BASH_SOURCE[0]}") DAYS PATH ..."
    exit 1
}

days="${1:-}"
if [[ -z $days ]]; then
    usage
fi
shift

if [[ $# -eq 0 ]]; then
    usage
fi

# Skip when on CI and CACHE_POLICY does not involve push
if [[ -n ${CI:-} && ! ${CACHE_POLICY:-} =~ push ]]; then
    echo "Skipping cleaning on CACHE_POLICY=${CACHE_POLICY:-}"
    exit
fi

# Filter out not existing paths to prevent errors
paths=()
for path in "$@"; do
    if [[ -e $path ]]; then
        paths+=("$path")
    else
        echo "WARN: '$path' does not exists"
    fi
done

# Clean
if (( ${#paths[@]} )); then
    echo "Cleaning files older than $days days"
    find "${paths[@]}" -type f -mtime "+$days" -delete
    echo "Cleaning empty directories"
    find "${paths[@]}" -type d -empty -delete
fi
