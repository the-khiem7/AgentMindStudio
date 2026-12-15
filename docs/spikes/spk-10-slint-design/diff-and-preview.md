# SPK-10 - Diff and preview experience, apply review, rollback (AMS-Q24, AMS-Q15)

Date: 2026-12-15. Sources: use guide FLOW-3 to FLOW-6, FLOW-16, FR-SYNC-*, FR-SAFE-*; `spikes/design-studio/ui/diff.slint`, `sheets.slint`, `data.slint`; crate facts in README section 2. Design intent only; nothing has been rendered.

## 1. One worked example

Everything below uses one planned write taken from the fixtures: add `local-tool` (from the Copilot CLI user file `mcp-config.json`, fixture case `valid-layers`) to Kilo's global `kilo.jsonc` (fixture case `comments`, which carries a line comment, a trailing comment and a block comment).

Source (Copilot CLI): `command: "ams-fake-tool"`, `args: ["--mode","read"]`, `env: {AMS_FAKE_LOCAL_TOKEN: "${AMS_FAKE_LOCAL_TOKEN}"}`, `tools: ["*"]`.
Target (Kilo): `type: "local"`, `command: ["ams-fake-tool","--mode","read"]`, `environment: {AMS_FAKE_LOCAL_TOKEN: "{env:AMS_FAKE_LOCAL_TOKEN}"}`, `enabled: true`. The `tools` policy has no Kilo equivalent and is dropped, so the target is classed Convertible with one loss.

## 2. Two views of the same plan

### Semantic (default)

A table of what the change means, one row per field, grouped by the sections the use guide names (endpoint or command, arguments, enabled state, credential binding, client-only fields, compatibility and loss, source layer).

| Section | Source | After write | Mark | Meaning in plain words |
|---|---|---|---|---|
| Command | `ams-fake-tool` | `["ams-fake-tool","--mode","read"]` | Changed | Kilo keeps command and arguments in one list. Same program, same arguments. |
| Arguments | `--mode read` | merged into command | Changed | Converted without loss. |
| Transport | `stdio` | `local` | Changed | Kilo calls a stdio server local. |
| Credential binding | `${AMS_FAKE_LOCAL_TOKEN}` | `{env:AMS_FAKE_LOCAL_TOKEN}` | Value differs, redacted | The name is kept. The value is never read. |
| Enabled state | not stated | `true` | Added | Kilo needs an explicit flag. |
| Client-only fields | `tools: ["*"]` | not supported | Removed | Dropped. This is the reason for "Convertible with 1 loss". |
| Source layer | Copilot CLI user layer | Kilo global layer | Unchanged | Both are user-owned and writable. |

Reasons for being the default: the user's question is "what does this mean", not "which bytes move" (FLOW-5), and it is where a loss is stated in words. A summary line above the table counts the effects ("3 changed, 1 added, 1 dropped, 3 comments kept, 1 value redacted"). Every row carries a mark glyph and a word (`MarkBadge`), and an accessible label that reads the whole row as a sentence.

### Raw

A line diff of the real target file with line numbers and a sign column that is text: `+` added, `-` removed, `~` changed or value redacted, `=` kept. The right margin of a line may carry a word note ("Comment kept", "Comma added", "Value differs, redacted"). Added rows are tinted with `diff-add`, removed rows with `diff-del`, changed rows with `diff-chg`; none of that is needed to read the diff.

Layout: two forms, chosen by a segmented control (a radio group in the accessibility tree).

| Form | When | How |
|---|---|---|
| Side by side (default at 1100 px or wider) | wide window | two panes over the same line model; a line that exists on one side only leaves a hatched padding row on the other side so rows stay aligned; the two scroll positions are bound; no wrapping, so line numbers stay true |
| Unified | narrow window, 200 or 400 percent, or the user's choice | one pane, both line numbers, same signs |

In both forms the pane title names its side ("Current file", "After write") so no meaning rests on left or right position (use guide section 1, coverage stacking rule, applied to diff too).

## 3. What survives, and how that is shown

The Raw diff of the example, as the design draws it (`Sample.raw-lines`):

```
   1  1  =  {
   2  2  =    // comment above the first server must survive a no-op round trip       Comment kept
   3  3     "mcp": {
   4  4     "first": { ... }, // trailing comment                                       Comment kept
   5  5  =    /* block comment between servers */                                      Comment kept
   6  6  ~    "second": { "type": "local", "command": ["ams-fake-tool"] },            Comma added
      7  +    "local-tool": {
      8  +      "type": "local",
      9  +      "command": ["ams-fake-tool", "--mode", "read"],
     10  ~      "environment": { "AMS_FAKE_LOCAL_TOKEN": "Redacted value" },        Value differs, redacted
     11  +      "enabled": true
     12  +    }
   7 13     }
   8 14  }
```

- Comments and layout that survive are drawn with the sign `=` and a `link-tint` background plus the word "Kept" or "Comment kept". Unchanged context lines carry no mark. The difference between "unchanged" and "kept on purpose" matters here because the promise is "comments survive", and a reader needs to see where they are. Which lines count as kept comes from the parser's span map (SPK-6), not from the diff algorithm: the diff only says the line did not change.
- Formatting that the write must touch is shown as a change with its own note: the comma added to the `second` entry is a `~` line with a highlighted comma span and the note "Comma added". A write that would reformat lines it was not asked to change is visible as a `~` line with no reason, which is the signal to block (INV: unknown fields and formatting preserved or the operation is blocked, business rule 5).
- Unknown and client-only fields on the target that the plan does not touch are not in the diff; the semantic view has a row for any such field the plan would drop.
- Hunk context is the whole file for files under about 300 lines; above that, three lines of context per hunk with a "Show 120 unchanged lines" row (not sketched).
- Redacted values keep the non-secret name and replace only the value with the words `Redacted value`; the accessible label reads "Value differs, redacted"; copy actions copy the redacted form (A11Y-4).

## 4. The apply review: where it lives and what it holds (AMS-Q15 placement, task text AMS-Q24)

### Decision

A modal side sheet, 560 px wide, in the window, over the comparison.

| Option | For | Against | Decision |
|---|---|---|---|
| Side sheet over the page (chosen) | the evidence (the diff or plan) stays on screen on the left, so the user confirms what they just read; fits "Cancel first, Apply last" with a trap; slides in with the sheet motion token | takes 560 px; below 720 px it must become full width | chosen |
| Centered dialog (`Dialog` or `PopupWindow`) | familiar | hides the evidence; a popup window has open accessibility-tree work upstream (issue 15057, SPK-1 accessibility.md); long content (steps, targets, rollback) fits a dialog badly | rejected |
| A full page "Review" step | plenty of room, simple focus | breaks the sense of the last step; no longer a gate | rejected for the final review; used for the Plan page before it |
| Inline expand under the diff | no overlay | no focus trap; Apply is one scroll away from an unread diff | rejected |

The plan itself is a page (SCR-6, `PlanScreen`): choose targets, resolve each conflict, see the route drawing and the secret dependency names, read the diff. The sheet is only the final gate, so it can stay short.

### Contents of the sheet (FLOW-6), top to bottom

1. Heading (phase-correct): "Review before writing" with the sentence "Nothing has been written yet. This is the last step before files change."
2. Risk first, when any: a warning callout for the dropped field. With no material warning the callout is absent and the sheet is shorter.
3. What will change: operation ("AddBinding: local-tool"), a one-line summary (including "credential bindings untouched"), then one card per chosen target with exact path, layer, compatibility word, reload guidance and a note. Unchosen targets are not shown here.
4. "Show raw diff": an inline unified diff, 220 px high, for readers who want to see it in the sheet.
5. What happens, in order, as a list with a state glyph per step: plan generated against observed hashes; re-check that target files did not change; snapshot "will be created immediately before change"; write each target atomically; re-read and re-validate through the adapter.
6. Rollback: one paragraph saying what restores automatically on failure and where the snapshot stays afterwards.
7. Acknowledgements (only before execution): one checkbox per material warning (the dropped field) and one for the targets.
8. Footer: Cancel, then Apply, in that focus order (the use guide asks for Cancel before Apply; initial focus lands on Cancel). Apply is disabled until the acknowledgements are checked, and the reason is text under the button and in its accessible description ("Confirm the targets to enable Apply.").

### Behaviour

- Focus: opening the sheet moves focus to Cancel. Focus order is Show raw diff, the acknowledgement checkboxes, Cancel, Apply. Tab on the last enabled control wraps to Show raw diff and Shift+Tab on Show raw diff wraps to the last enabled control. The trap is a `FocusScope` that is an ancestor of every control in the sheet, because `capture-key-pressed` only reaches ancestors of the focused element (FocusScope docs, D1). The restore, confirm and About sheets reuse the frame with their own wrap logic and focus their first button on open (added and observed in proof 5). While applying, focus parks on the sheet region and Tab stays there; first-run defects and fixes are in `results.md` proofs 3 and 5. Escape cancels only while the phase is "review". Closing returns focus to the page; the exact invoker restore ("Review plan" button) needs a host-side focus helper, proof 5. The sketch falls back to the main region.
- Phases: review, applying, done, failed and restored. In "applying" Cancel is unavailable with the reason in its description, and the steps list shows the running step. In "done" the title becomes "Change applied and verified", the callout names the snapshot as created, and a "Review restore" button appears. In "failed" the callout is an assertive danger callout in the four-part form ("Kilo changed after this plan was created. Nothing was written. Rescan the target and review a new plan.") with "Rescan and compare" as the primary action.
- Wording is phase-correct: "will be created" before execution, "was created" only after the snapshot is verified.
- Stale plan: if any observed hash differs at the re-check step, the sheet moves to the failed phase and no write begins (FLOW-15, FR-COV-4).
- Narrow: full window width; the diff inside the sheet stays unified.

## 5. How rollback is reached

Four entry points, one destination (the restore review sheet, FLOW-16):

| Entry | Where | When it appears |
|---|---|---|
| Status strip chip "Last change op-0007. Review restore" | every page | after any successful write, until the next |
| Apply sheet, phase "done" | the apply sheet | immediately after success |
| Activity list, per operation "Review restore" | SCR-10 | always for restorable operations; an operation that wrote nothing explains why restore is unavailable |
| Automatic restore on failure | inside the apply sheet, phase "failed" | not user-initiated; reported in the same sheet and in Activity |

The restore review shows: original and current fingerprints, the snapshot id and verification state, a restore diff (current to after-restore) in the same Raw component, and a note that the file is re-read and re-validated afterwards. If a target changed externally since the operation, "Restore snapshot" is disabled and the reason is beside it ("Resolve the external change first"), with a warning callout that names the next step (rescan and compare). Restoring is itself a planned, audited operation and never deletes the record it restores from (FR-SAFE-2); the sheet's subtitle says so.

## 6. Engine and data flow (AMS-Q24)

```
adapters: parse + normalize (source, target)
   -> plan (field choices, losses, preconditions with hashes)
   -> semantic differ  ------------------------------> SemanticRow[]            (Rust, own code)
   -> render target text (preserve comments, order)
   -> raw line diff: similar::TextDiff::from_lines ---> hunks
      word spans inside changed lines ----------------> Seg { text, emph }
   -> parser span map marks comments/format kept -----> Mark.preserved
   -> redaction pass (names kept, values replaced) ---> Mark.redacted
   -> view model: DiffLine[] / SemanticRow[] of redacted strings only
   -> Slint models (ListView rows)
```

| Concern | Decision | Why |
|---|---|---|
| Semantic differ | own code over the normalized models | a line diff cannot say "transport renamed" or "field not representable"; the pack's classification (exact, convertible, partial, unsupported, blocked) is computed here |
| Raw line diff | `similar` 3.3.0 | one dependency with line diff, inline changes (feature `inline`, verified in proof 7.5), unified output for tests; Apache-2.0 |
| Alternatives kept | `imara-diff` 0.2.0 if a large file ever makes `similar` slow; `diffy` 0.5.2 if AMS must apply a stored patch | not needed on config-sized inputs |
| Syntax highlighting | none in MVP | `syntect` or tree-sitter add size and a second source of truth for what a comment is; the diff gets all the meaning it needs from marks, signs and notes. Revisit for Raw Config after GT-07 |
| Row rendering | `ListView` of `DiffRow`; each row a horizontal layout of one `Text` per segment, mono font, `Rectangle` behind an emphasised segment | per-word emphasis without rich text; virtualised rows; line numbers true because lines do not wrap |
| Large diffs | cap at about 5,000 rows per pane; beyond that show a summary and offer "Open in the default editor" (read-only copy) | `ListView` virtualises; proof 7.5 measured 5,000 rows at a median frame gap of 16.4 ms, p95 19.6 ms |
| Redaction position | before the view model | so no Slint string or accessible property can hold a secret (TST-56) |

## 7. Accessibility of the diff

- Each raw row is a `list-item` whose label reads: sign, word, which line number, note ("+ Added, new line 7"). Padding rows say "No line on this side" and are skipped by the mark word.
- The diff controls (view, layout, hunk navigation, Show raw diff) are ordinary buttons or radio items reachable by Tab; the raw panes themselves do not trap focus (they hold no focusable text; scrolling is by arrow keys through the list view or the scroll bars).
- Semantic table rows read as full sentences (field, mark, source, after write, meaning).
- Contrast: row tints use `text` on tint at 12.25 or better in dark and 13.47 or better in light (tokens.md). The `=` kept rows use `link-tint`, not a separate green and red scheme.
- Not colour only: sign, word, glyph (semantic view), tint.

## 8. Still needing a hands-on proof

Answered on 2026-12-15 (`results.md` proof 7.5): 5,000 per-segment rows scroll smoothly in one pane; the `similar` inline API is `iter_inline_changes` behind feature `inline`. Still open: whether two bound `ListView`s keep scroll in step (the Compare page squeezes the diff to one row, so it was not measured); keyboard scrolling of the raw panes (they have no tab stop); how Narrator reads the `list-item` labels (screen reader blocked); mono column alignment at text size 2.25.
