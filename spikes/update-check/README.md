# update-check

Probe for SPK-11 (AMS-Q54): the notify-only update check.

- `update-check <current-version> [owner/repo] [--file <releases-latest.json>]`
- Exactly one HTTPS GET to `https://api.github.com/repos/<owner>/<repo>/releases/latest`, made only when the command runs (in the product: when the user presses "Check for updates"). No timer, no start-up call, no background thread.
- With `--file` the same evaluation runs on a saved response and no network is used (tests, offline runs).
- Output: one JSON line `{"state": "up_to_date|update_available|ahead|no_release|error", "current", "latest", "page_url"}`. The page URL is the release's `html_url`, accepted only when it is an `https://github.com/<owner>/<repo>/releases/...` address, otherwise rebuilt from the tag.
- Nothing is downloaded or executed; the product opens the page URL in the default browser after the user confirms.
- Unit tests: `cargo test`.