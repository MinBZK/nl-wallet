# AI Accessibility Scan

Checks the screens the e2e suite visits against WCAG 2.1 AA, using Claude on the page source and screenshot of
each screen. The result is an axe-core report, `A11Y-REPORT.json`, which Quality Time reads.

The scan only reads captures. It never builds, launches or drives the app, so criteria that need a live session
(focus, keyboard, reflow, orientation) are out of scope; see the coverage map in `wcag21aa.md`.

## Files

- `scan.sh <captures-dir>`: reviews every capture with a separate `claude -p` call and writes `A11Y-REPORT.json`.
- `fetch-captures.sh <dir>`: downloads the latest captures of both platforms from MinIO (CI only).
- `review-prompt.md`: the instructions per screen. `scan.sh` appends `wcag21aa.md` and `false-positives.md`.
- `wcag21aa.md`: the ruleset, with per rule its axe id, tags, impact and how to detect it.
- `false-positives.md`: accepted findings that the scan leaves out.
- `result-schema.json`: the structured output of one review.

Per capture, `results/` holds the review (`<screen>.<platform>.json`) and the raw Claude output with token usage
(`.out`).

## Captures

`MobileActions.captureA11ySnapshot(screenName)` in `uiautomation/` writes `<screen>.<platform>.xml` (Appium page
source) and `<screen>.<platform>.png`, plus one `<platform>.<environment>.device.json` per run with the display
scale that the target-size check needs. It only does so with `ENABLE_A11Y_CAPTURES=true`; the default output
directory is `uiautomation/build/a11y-captures/` (`-DA11Y_CAPTURE_DIR` overrides it).

```bash
cd uiautomation
./gradlew test --tests feature.security.SetupSecurityTests \
    -DENABLE_A11Y_CAPTURES=true \
    -Dtest.config.app.identifier="nl.ictu.edi.wallet.latest" \
    -Dtest.config.device.name="emulator-5554" \
    -Dtest.config.platform.name="Android" \
    -Dtest.config.platform.version="14.0" \
    -Dtest.config.remote=false \
    -Dtest.config.automation.name="UIAutomator2"
```

Pass the flag as `-D`: `build.gradle.kts` forwards it to the test JVM, whereas an exported environment variable does
not reach a Gradle daemon that was already running. Run the iOS tests (`-Dtest.config.platform.name="iOS"`,
`-Dtest.config.automation.name="XCUITest"`) into the same directory to scan both platforms together.

On `main`, the e2e jobs store the captures as `qt/quality-time/a11y-captures/e2e-{android,ios}.zip` in MinIO. The
two archives are refreshed independently, so Android and iOS can come from different commits; the job log names
both.

## Running locally

```bash
deploy/qa-util/ai-a11y-scan/scan.sh uiautomation/build/a11y-captures
```

`SCAN_MODEL` (default `claude-sonnet-4-6`) and `SCAN_PARALLEL` (default 8) override the model and the number of
simultaneous reviews.

## CI

A pipeline schedule on `main` with the variable `SCHEDULED=ai-a11y-scan` runs the scan; to start it by hand, run a
pipeline from the GitLab web UI with that variable.

`ai-a11y-scan-fetch-token` reads the Claude token from the `nl-wallet-anthropic` k8s secret, and `ai-a11y-scan`
fetches the captures, runs `scan.sh` and stores `A11Y-REPORT.json` in MinIO (`qt/quality-time/a11y-results/`,
`main` only). The job fails when a capture has no valid review after two attempts, so Quality Time never gets a
partial report.

Results are in Quality Time: subject "Wallet App", metric "Accessibility violations". Triage a finding there, or
add it to `false-positives.md` when the scan should stop reporting it.
