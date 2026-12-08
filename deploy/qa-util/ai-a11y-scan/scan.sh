#!/usr/bin/env bash
set -euo pipefail

captures=$(cd "${1:?usage: ./scan.sh <captures-dir>}" && pwd)
cd "$(dirname "$0")"

export CAPTURES=$captures
export MODEL=${SCAN_MODEL:-claude-sonnet-4-6}
export SCHEMA=$(cat result-schema.json)
# Thinking took ~85% of the output tokens per capture, and the token is a capped subscription.
export MAX_THINKING_TOKENS=${MAX_THINKING_TOKENS:-0}

rm -rf results
mkdir results
cat review-prompt.md wcag21aa.md false-positives.md > results/system-prompt.md

scale() {
  [[ $1 == *.ios ]] && { echo 1; return; }
  # Android captures come from devices with different densities; the root width tells which one.
  local width=$(grep -o -m1 '<hierarchy [^>]*' "$CAPTURES/$1.xml" | grep -o ' width="[0-9]*"' | tr -dc 0-9)
  jq -s --argjson width "${width:-0}" \
    '[.[] | select(.screen_width == $width and .scale > 0) | .scale] | unique | if length == 1 then .[0] else "unavailable" end' \
    "$CAPTURES"/android.*.device.json 2>/dev/null || echo unavailable
}
export -f scale

review() {
  local name=${1%.xml}
  local scale=$(scale "$name")
  for attempt in 1 2; do
    if claude -p "Page source: $CAPTURES/$name.xml
Screenshot: $CAPTURES/$name.png
Geometry scale: $scale" \
      --model "$MODEL" \
      --append-system-prompt-file results/system-prompt.md \
      --tools Read --allowedTools Read --add-dir "$CAPTURES" \
      --json-schema "$SCHEMA" --output-format json |
      # With "verbose" on in the user's settings, claude prints the whole transcript as an array.
      jq 'if type == "array" then last else . end' > "results/$name.out" &&
      jq -e .structured_output "results/$name.out" > "results/$name.json"; then
      jq -r --arg name "$name" '"\($name): \(.usage.output_tokens) output tokens, $\(.total_cost_usd)"' "results/$name.out"
      return 0
    fi
  done
  echo "$name: no result" >&2
  return 1
}
export -f review

shopt -s nullglob
xmls=("$CAPTURES"/*.xml)
(( ${#xmls[@]} )) || { echo "No captures in $CAPTURES" >&2; exit 1; }
# The capture writer saves the page source before the screenshot, so a failed screenshot leaves half a pair.
for xml in "${xmls[@]}"; do
  [[ -s $xml && -s ${xml%.xml}.png ]] || { echo "Incomplete capture: ${xml##*/}" >&2; exit 1; }
done
printf '%s\0' "${xmls[@]##*/}" | xargs -0 -P "${SCAN_PARALLEL:-8}" -I{} bash -c 'review "$1"' _ {}

jq -n '[inputs
  | (input_filename | ltrimstr("results/") | rtrimstr(".json") | split(".")) as [$screen, $platform]
  | {url: "\($screen)@\($platform)", violations, incomplete}
  | (.violations[], .incomplete[]) |= . + {helpUrl: "https://dequeuniversity.com/rules/axe/4.12/\(.id)?application=axeAPI"}
]' results/*.json > A11Y-REPORT.json
jq -s -r '"Total: \(map(.usage.output_tokens) | add) output tokens, $\(map(.total_cost_usd) | add)"' results/*.out
