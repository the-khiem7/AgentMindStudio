# SPK-10 - App shell, navigation, screens and states

Date: 2026-12-15. Sources: the pack use guide (sections 1 to 6), `spikes/design-studio/ui/*.slint`, fixtures under `fixtures/clients/`. Proofs 1 and 2 ran on 2026-12-15: every screen and state compiles and renders (`shots/`, `results.md`); the layout defects found are listed in `results.md` proof 2.

## 1. Shell

```
+----------------------------------------------------------------------------------------------+
| [Skip to content] (o) Overview > ...crumbs   [Last change op-0007. Review restore]           |  banner
|                                                [lock Read-only] [check 3 ready, 1 warning...] |
+-------------+--------------------------------------------------------------------------------+
| Overview    |  Page heading            (focus target on every route change)                   |
| Clients     |  -------------------------------------------------------------------------      |
| Inventory   |  StateFrame: ready | loading | empty | error | busy | conflict | stale           |  main
| Coverage    |                                                                                  |
| Skills      |                                              [ side sheet: apply or restore ]    |
| Activity    |                                                                                  |
| Settings    |                                                      [toast, supplemental]       |
+-------------+--------------------------------------------------------------------------------+
  navigation
```

- Landmarks: banner, navigation, main (Slint 1.17 and later provide these roles; SPK-1). The skip button is the first tab stop and moves focus into `main`. Slint has no skip-link role (SPK-1), so it is a real, always visible quiet button.
- The status strip always shows two facts the pack requires at every moment: the mode chip (`Read-only` with a lock glyph, or `Standard mode`) and the scan health summary (a polite live region, so completion is announced once).
- Rollback is one step away from anywhere after a successful write: the strip shows "Last change op-0007. Review restore", which opens the restore review (section 5, diff-and-preview.md).
- Breadcrumb keeps client, surface, layer and artifact context (use guide section 1). Each crumb is a button; the last is the current page.
- Navigation: a vertical list of seven items (Overview, Clients, Inventory, Coverage, Skills, Activity, Settings), each a list item with `accessible-item-selected`, a lit bar on the left edge and a heavier weight for the current one (shape and weight, not only colour). Compare, Plan, Raw Config and Instruction comparison are not nav items: they are reached from the flow that needs them, and the breadcrumb says where they sit.
- Narrow (below 720 px, which is 400 percent scale on a 1280 px window): the left navigation becomes a one-row segmented control, the coverage grid becomes the stacked list with explicit surface headings (A11Y use guide section 1), the sheet is full width, "Last change" collapses into the Activity page.
- Density: comfortable or high density from Settings (`Tokens.density`); at 200 percent scaling the grid legend and header remain understandable because legend entries are glyph plus word.
- Focus: on each route change the new page heading takes focus (A11Y-2). Slint has no heading role, so the heading is a focusable text whose accessible label ends in ", heading" (SPK-1 workaround).
- First launch: read-only mode, Overview, with the list of locations that will be read shown before the Scan button (FLOW-1). No wizard asks for writes.

## 2. Page states

Every screen body sits in a `StateFrame` (`frames.slint`), so the seven states are designed once.

| State | What the user sees | How it is announced | Gallery value |
|---|---|---|---|
| ready | the screen | none | `PageState.ready` |
| loading | five skeleton rows, "Cancel scan" | polite: "Scanning known global locations" | `loading` |
| empty | an empty-socket drawing, title, one explanatory sentence, one action. A missing client is a fact about the host, not an error | read as one block | `empty` |
| error | `ErrorPanel` (SCR-8): what failed, what was protected, cause, actions Retry check, Open diagnostics, Copy issue report, Cancel; red 2 px border plus glyph plus title | assertive, once; the panel takes focus | `error` |
| busy | a link-tint progress banner with a named task and Cancel; the body stays visible at 60 percent opacity and its actions stay unavailable | polite status text | `busy` |
| conflict | a warning callout naming the unresolved choice above the content | polite | `conflict` |
| stale | "Changed externally" callout: the pending plan was invalidated, nothing was written, button "Rescan and compare" (FLOW-15) | polite | `stale` |

Confirmation states are the sheets (section 4), not page states.

## 3. Screens, mapped to flows

| Screen | Sketch component (`screens-*.slint`) | Flows | What it shows | Fixture data used |
|---|---|---|---|---|
| SCR-1 Overview and scan health | `OverviewScreen` (a) | FLOW-1, FLOW-15 | the locations to be read, Scan now, custom path, five `SurfaceCard`s (collapsible, Enter or Space), scan summary callout | five surfaces from the five client folders; Kilo shown with `kilo.json` and `kilo.jsonc` both present (case `both-extensions`); Copilot VS Code with a profile without its own `mcp.json` (profile-resolution `profile-without-own-mcp`); Codex `AGENTS.md` as a reparse point note |
| SCR-2 Clients and client detail | `ClientsScreen` (a) | FLOW-9 | client picker, `LayerStack` of nearest-first layers, selected-layer detail (path, format, owner, writable, reload, consumers), Effective view toggle shows "Shadowed" on lower layers | Codex `valid-layers`: user `config.toml` and the closer project `config.toml` (kept as a separate layer, not flattened); managed policy "not present" |
| SCR-3 Inventory | `InventoryScreen` (a) | FLOW-2, FLOW-10, FLOW-11 start | `TreeInventory` (MCP, Skills, Instructions with bindings beneath), filter box, client filter, structured detail with a Raw view that shows `Redacted value`, `Sync to...` (guarded) | `primary-alias` and `secondary-alias` (case `binding-diff`, same endpoint `shared.example.invalid`, token names A and B); `local-tool` (command `ams-fake-tool --mode read`) |
| SCR-4 Coverage matrix | `CoverageScreen` (a), `CoverageGrid`, `PlainTable` | FLOW-2, FLOW-3, FLOW-4, FLOW-15 | 5 columns (Copilot CLI, Copilot VS Code, Codex, Kiro, Kilo), six states, credential-difference dot as a separate indicator, legend, Matrix and List toggle, instructions tab informational | MCP rows `collision`, `primary-alias`, `local-tool`, `remote-beta`; skill rows `ams-valid-skill`, `ams-dup-skill`; one instruction row. The Kiro `collision` conflict is illustrative: it uses the Kiro `layer-workspace` fixture endpoint `two.example.invalid`, treated as a user-added custom global root (FR-DISC-5) |
| SCR-5 Comparison workspace | `CompareScreen`, `BindingCard` (b), `DiffView` | FLOW-3, FLOW-4, FLOW-5 | two binding cards (speech names them Left and Right), explanation of what is possible, the conflict actions with reasons beside any disabled one, Semantic and Raw tabs, "Review plan" only | name collision `collision` (two endpoints); alias pair `primary-alias` and `secondary-alias`; semantic and raw rows from `local-tool` to Kilo (`kilo.jsonc` comments case) |
| SCR-6 Plan review (page) and final apply review (sheet) | `PlanScreen` (b), `ApplyReview` (sheets) | FLOW-6, FLOW-11, FLOW-13 | targets chosen by the user (never preselected silently), compatibility per target, a conflict action per chosen target (keep, overwrite, renamed copy, merge supported fields, skip), cable route drawing, secret dependency names, diff, then the sheet | targets Kiro (exact), Kilo (convertible, 1 field dropped, 3 comments kept), Codex (partial, intentional override kept), Copilot VS Code (blocked, profile unresolved) |
| SCR-7 Skills catalog | `SkillsScreen` (b) | FLOW-12, FLOW-13, FLOW-7 | Discover, Installed, Initialize tabs, source search, list, detail with files and manifest facts, targets, exact operation text, telemetry switch shown before first run, guarded Install | `ams-valid-skill` (valid), `ams-colon-skill` (YAML front matter fails), `ams-bom-skill` (byte-order mark warning, ASM-10) |
| SCR-8 Operation error panel | `ErrorPanel` (frames) | FLOW-7, section 4 of the use guide | four parts as above; used by Skills and as the generic `error` state | skills runner incompatible example; expected pin versus sanitized observed contract |
| SCR-9 Instruction comparison (read only) | `InstructionScreen` (b) | FLOW-8 | a persistent Read-only chip and one sentence before any content; per-client activation, precedence and path notes; actions limited to copy a redacted summary and open the source location | Codex `AGENTS.override.md` selected over `AGENTS.md`; Kiro steering with four inclusion modes and a `file match` file missing its pattern |
| SCR-10 Activity and History | `ActivityScreen` (c), `RestoreReview` | FLOW-16 | operation list (arrow keys, Enter), detail, "Review restore" opens the restore sheet; an operation that wrote nothing explains why restore is unavailable | three sample operations: succeeded, recovered, failed with nothing written |
| SCR-11 Settings | `SettingsScreen` (c) | FLOW-1 (custom paths), FR-SAFE-5, NFR-3 | mode (Read-only, Standard), theme, density, reduce motion, custom global paths, diagnostics export (unavailable until its redaction tests pass, with the reason beside it) | none |
| SCR-12 Raw Config editor | `RawScreen` (c) | FLOW-14 | file name, unverified-version warning, reveal switch (per edit), plain `TextEdit`, "Review changes" opening the same apply sheet; an instruction source shows a refusal callout instead | Kilo `kilo.jsonc` with comments |

Flows not carried by a screen of their own: FLOW-15 (external change) is the `stale` state of every screen plus Rescan; FLOW-17 (profiles) is post-MVP and not designed here.

## 4. Sheets and confirmations

| Sheet | Opened by | Content |
|---|---|---|
| Apply review (`ApplyReview`) | "Continue to final review" (Plan), "Review changes" (Raw Config) | see diff-and-preview.md section 4 |
| Restore review (`RestoreReview`) | Activity, status strip chip, apply sheet after success | original and current fingerprints, snapshot, restore diff, post-restore validation note; "Restore snapshot" is unavailable while a target changed externally, with the reason beside it |
| Confirm (`ConfirmSheet`) | "Link as one logical MCP"; the removal family (one sheet instance per command, not yet drawn separately) | what changes, the exact bindings listed, Cancel and one confirm button; the link confirmation says it changes AMS metadata only |

All sheets are modal in-window overlays with the same frame (`SheetFrame`): a named region, a scrim that blocks the pointer, Escape handling, and a Tab and Shift+Tab wrap between the first and last control.

## 5. Cross-flow rules and where they live

| Rule (use guide) | Where it is built |
|---|---|
| Disabled actions stay discoverable with adjacent explanatory text | `GuardedButton`: reason text under the button and in its accessible description |
| Toasts are supplemental; the durable result stays in the page or in Activity | `Toast` for scan completion only; results live in callouts and the Activity list |
| Raw views redacted by default | view model strings are already redacted; Raw Config has the only reveal switch, per edit |
| Comparison never mutates; the next step is "Review plan" | `CompareScreen` has one forward button, "Review plan"; no component on SCR-5 calls a write |
| Apply never straight from coverage or diff | the only path to a write is Plan page, then the apply sheet; Raw Config also ends in the same sheet |
| Instruction screens expose no mutation entry point (FR-INS-4, TST-54) | `InstructionScreen` declares only `copy-summary` and `open-location` callbacks; a test enumerates callbacks of every component reachable from the instruction route |
| Removal family stays four separate commands (FR-MCP-11) | not drawn beyond `ConfirmSheet`; each command is a separate button in the Inventory detail with its own sheet text (to be sketched next, now that the direction is decided) |
| Phase-correct wording (before: "will be created immediately before change"; after: "created") | `Sample.steps` text and the apply sheet title and callouts per phase |
| Four-part error | `ErrorPanel` |
| Plain-language label beside client-native term (A11Y-6) | cards and KV rows pair both, for example "Override selection" next to the `AGENTS.override.md` file name |
