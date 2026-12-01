# Person Reviews Form Design Document

## Overview

In Settings, the owner enters each kind of change under "Changes a person reviews" in separate Name and Description fields. When a kind cannot be saved, the form shows each reason under the field it is about, including which part is missing. The stored kinds and the save request keep their shape. The Settings response adds the factory's own category names, and SettingRow's refusal focus and unsaved-change notice are corrected.

### Referenced UI Spec

- UI Spec path: `docs/ui-spec/oven-spring-ui-spec.md`, Component: PersonReviewsRow, with its rows under AC Traceability, Reuse Map, Golden States, Keyboard Navigation and Screen Reader
- Prototype: `docs/ui-spec/assets/person-reviews/prototype.html`
- Behavior, states, refusal texts and focus are inherited from them and not restated here unless the implementation needs them.

## Background and Context

### Prerequisite Documents

- `docs/prd/merge-gate-prd.md` (AC-069): the owner names each kind and describes it in their own words. What a kind does is unchanged.
- `docs/prd/install-and-set-up-prd.md` (AC-059): the owner sets this in the dashboard.
- `docs/prd/dashboard-progress-prd.md` (AC-048, AC-055): WCAG 2.2 AA in both themes; the dashboard is reachable only from its own machine.
- `docs/prd/oven-spring-product-wide-prd.md` (AC-050): all text is in English.
- `docs/adr/ADR-0002-embedded-web-dashboard.md`: the React dashboard is embedded in the binary and uses the daemon's JSON API.
- `docs/design/owner-interface-design.md`: the `GET /settings` and `PUT /settings/{section}` contract, and how Settings drafts are kept and discarded.
- `docs/design/distribution-design.md` (Configuration): the rules for `person_reviews`. The enforced rules do not change. Its wording leaves out `factory-configuration`, which `check_shape` also refuses as a name, and is corrected (Implementation Order 4).

### External Resources Used

None. The prototype and the tokens are in the repository.

### Requirement Convergence

- **Outcome**: In Settings, the owner can add a kind of change under "Changes a person reviews" without having to enter its name and description as one colon-separated line, and when it cannot be saved because its name or description is missing, Settings says which is missing.
- **Non-Goals**: None stated.
- **Left open by the owner**: None.

The owner's words are the two problems in GH-18 and "Binding" (`sources/answers/GH-18-spec-76.md`). That answer binds the build to the prototype's layout, spacing and on-screen words, except where the UI Spec says otherwise.

### Standards and Assumptions

#### Applicable Standards

- [x] Dashboard text tells the owner what is happening and what to do next, in words they understand `[explicit]` - Source: `dashboard/AGENTS.md`
- [x] No import cycles, no floating promises, no unsafe type assertions; a role with a native element uses that element `[explicit]` - Source: `dashboard/biome.json`; for the last, the Biome run in the UI analysis (`kind-group`)
- [x] API types are generated from the Rust types `[explicit]` - Source: `crates/server/src/types.rs`
- [x] A larger Settings editor has its own file in `app/settings/` and takes its values and `onSave` as props; `sections.tsx` connects it to the settings `[implicit]` - Evidence: `LinesSetting.tsx`, `sections.tsx:HeldRow` - Confirmed: Yes
- [x] A fixed list the product owns reaches Settings in the Settings response `[implicit]` - Evidence: `Settings.always_denied` (`crates/server/src/settings.rs`), read by `sections.tsx:Denied` - Confirmed: Yes

#### Assumed Behaviors

- [x] A row can refuse a save without sending it. - Evidence: `sections.tsx`, Issues at once and Escalation return reasons from `onSave` - Design effect: if false, the form's checks would need another route - Confirmed: Yes
- [x] SettingRow shows a reason under the buttons exactly when its key is not in `fields`, and clears all reasons on Change, Cancel and a successful save. - Evidence: `SettingRow.tsx` (`others`, `close`, `changeButton`) - Design effect: kinds' ids can start again at 0 each time the form opens - Confirmed: Yes
- [x] Today a row that renders again while a refusal shows can move focus to the invalid field. - Evidence: the UI analysis saw it in the EscalationOff story with scripted input; the effect depends on `fields`, which callers create on each render - Design effect: SettingRow is corrected (Selected Design 4) - Confirmed: Yes
- [ ] `flushSync` from `react-dom` applies a state update before it returns, so the next line can focus what the update rendered. - Evidence needed: the early verification story passes; `react-dom` 19.3.1 is installed, and nothing in `dashboard/src` uses `flushSync` yet - Design effect: Selected Design remains valid; only how focus waits for the render would change (Risks and Mitigation) - Confirmed: No
- [ ] Enter in Name submits SettingRow's form, and a `fieldset` takes the prototype's grid layout. - Evidence needed: the first-kind story and the comparison with the prototype - Design effect: Selected Design remains valid (Risks and Mitigation) - Confirmed: No

#### Quality Assurance Mechanisms

- [ ] `pnpm run check:all` — Enforces: Biome, unused code (knip), tokens, types, build, Vitest with the stories (axe, light and dark), Playwright — Config: `dashboard/package.json`, `dashboard/vite.config.ts` — Covers: `dashboard/**` — Status: `adopted`
- [ ] Rust quality gate (fmt, clippy with warnings denied, workspace tests, release build, deny, machete) — Enforces: format, lints, behavior, build, dependencies — Config: `.github/workflows/ci.yml` — Covers: `crates/**` — Status: `adopted`
- [ ] Generated types check — Enforces: `types.gen.ts` matches the Rust types; regenerate with `OVENSPRING_WRITE_TYPES=1 cargo test -p ovenspring-server` — Config: `crates/server/src/types.rs` — Covers: `Settings` — Status: `adopted`

### Problem to Solve

The owner has to know a one-line format to enter two values. If they leave out the colon, the form takes the whole line as a name, and the error does not say what is missing.

### Current Challenges

- `sections.tsx:PersonReviews` joins each saved name and description into one line and splits it again at the first colon. A colon in a saved name moves the split, and a line break in a saved description adds lines.
- Only the form can see a repeated name or several unnamed kinds, because the request is a map. `check_shape` returns one refusal at a time, under `person_reviews`, and does not say which kind or field it is about.
- SettingRow was built for forms where the invalid field usually still has focus and every change fires an `input` or `change` event. A form with several fields and a Remove button breaks both assumptions.

### Requirements

#### Functional Requirements

- FR1: When the owner adds a kind of change under "Changes a person reviews" in Settings, they do not have to enter its name and description as one colon-separated line.
- FR2: When a kind of change cannot be saved there because its name or description is missing, Settings says which is missing.

#### Non-Functional Requirements

- **Accessibility**: WCAG 2.2 AA in both themes - Source: AC-048
- **Narrow screens**: no horizontal page scroll from 320px - Source: UI Spec, Layout Constraints

## Acceptance Criteria (AC) - EARS Format

### Entering kinds (FR1)

- [ ] **AC1** **When** the owner opens the form, the system shall show the saved kinds, or one blank kind when none is saved, with focus on the first Name. **When** they add a kind, fill in Name and Description, and save with Save or with Enter in Name, the system shall send the name and description as separate values and keep the other general settings unchanged. A kind with both fields blank shall not be sent. Saving with no kinds left shall send an empty map.
- [ ] **AC2** **When** the owner saves without editing a saved kind, the system shall keep its name and description, including a colon in the name and a line break in the description, apart from whitespace trimmed at either end. The closed row shall show the saved name in bold and the saved description separately.

### Refusals (FR2)

- [ ] **AC3** **When** the owner saves a kind with only its name or only its description missing, the system shall send nothing, show the UI Spec's text for the missing part under its field, and focus the first invalid field in form order.
- [ ] **AC4** **When** one save has several refusals, including a factory category name and an exact repeat of an earlier name, the system shall show them all at once, each under its own field with the UI Spec's text. Names that differ only in case are not repeats. The category names shall be those the Settings response carries, all six of the product's.
- [ ] **AC5** **While** refusals show, **when** the owner types in a later field, the system shall keep focus there and keep the refusals. Each refused save shall focus the first invalid field again.

### Adding, removing and leaving (UI Spec, PersonReviewsRow)

- [ ] **AC6** **When** the owner adds or removes a kind, the system shall move focus as the UI Spec says. **If** they removed a kind with text in either field and then open another Settings section, **then** the system shall show the unsaved-change notice. **If** they only added a blank kind and removed it, **then** it shall not.
- [ ] **AC7** **When** the owner removes a refused kind, the system shall remove only its refusals. They shall not move to another kind or under the buttons. **If** the server refuses the save under `person_reviews`, **then** the system shall show its reason under the buttons and keep the form as entered.

### Appearance (the owner's "Binding")

- [ ] **AC8** The closed row and the form shall match the prototype's layout, spacing and on-screen words, except where the UI Spec says otherwise, in the cases and by the comparison under Visual comparison. At 320px the page shall not scroll horizontally.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|------|------|-------------|
| New | `dashboard/src/app/settings/PersonReviewsRow.tsx` | The row, its draft, its checks and the group for one kind |
| Existing | `dashboard/src/app/settings/sections.tsx` | `PersonReviews` connects the new row to the settings; `namedLine` goes |
| Existing | `dashboard/src/app/settings/LinesSetting.tsx` | `show` goes; each value is shown as code |
| Existing | `dashboard/src/app/settings/Settings.module.css`, `SecretSetting.tsx` | Styles for a kind; `secretAction` becomes `startAction` |
| Existing | `dashboard/src/components/SettingRow/SettingRow.tsx` | When refusal focus moves; `changed` for its children |
| Existing | `crates/core/src/output.rs` | `Approval::built_in()` |
| Existing | `crates/server/src/settings.rs`, `dashboard/src/api/types.gen.ts` | `Settings.factory_categories`, and the regenerated types |
| Existing | `dashboard/src/fixtures/settings.ts` | `factoryCategories` |
| Existing | `dashboard/src/app/settings/SettingsView.stories.tsx`, `dashboard/e2e/settings.fixture.e2e.test.ts`, `crates/cli/tests/dashboard_int.rs` | Tests |
| Existing | `dashboard/e2e/support.ts`, `dashboard/e2e/events.fixture.e2e.test.ts` | The prototype comparison's helpers move from the events test to `support.ts`, and both tests use them |
| Existing | `docs/GUIDE.md`, `docs/design/owner-interface-design.md`, `docs/design/distribution-design.md`, `docs/ui-spec/oven-spring-ui-spec.md` | Document updates (Implementation Order 4) |

### Integration Points

- **Integration Target**: the Merging section of Settings, and the `general` save
- **Invocation Method**: `Merging` renders `PersonReviews`, which renders `PersonReviewsRow` and saves through `save('general', general(config, { personReviews }))`, as today

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `sections.tsx:PersonReviews`, `namedLine`, `general` | The row and the conversion being replaced; the save being reused |
| `sections.tsx:CATEGORIES` | The categories held by path: five names without `factory-configuration`, so it cannot supply the reserved names |
| `LinesSetting.tsx` and its callers | Only PersonReviews passes `show` |
| `SettingRow.tsx` | Focus, reasons and unsaved changes; its callers use `children(reasons)` |
| `SecretSetting.tsx` | Moves focus after a control is swapped; `secretAction` is `justify-self: start` |
| `Choices.tsx:fieldset`, `Choices.module.css:.group` | How the dashboard resets a `fieldset` |
| `output.rs:BUILT_IN`, `Approval::of` | The one definition of the six category names, and the exact match the check uses |
| `settings.rs:state`, `apply_general`, `save` | The response, the trimming of names and descriptions, and the final check |
| `prompt.rs` (Changes a person reviews), `owner.rs` (ready-to-merge notice) | Read the stored map, which keeps its shape |

### Fact Disposition Table

The first 8 rows are the codebase analysis's focus areas, and the other 15 are the UI analysis's.

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| dashboard/src/app/settings/sections.tsx:PersonReviews | What the owner can do in this row, and its summary | transform | Every action of today's form stays (add, rename, reword, remove, remove all, several in one save), now through separate fields. Pasting several `name: words` lines at once goes with the text format; no governing source promises it. The line under the name and the summary's look stay (Selected Design 2). | dashboard/src/app/settings/sections.tsx:685-720; dashboard/src/app/settings/LinesSetting.tsx:37-72; docs/ui-spec/oven-spring-ui-spec.md:418 |
| dashboard/src/app/settings/sections.tsx:namedLine | Saved kinds that the text format cannot hold | remove | `namedLine` goes. The summary, the form and the save use the saved name and description as two values, so colons in names and line breaks in descriptions survive (AC2). | dashboard/src/app/settings/sections.tsx:680-715; dashboard/src/app/settings/LinesSetting.tsx:49-50; crates/core/src/config.rs:539-554 |
| crates/core/src/config.rs:Config::person_reviews | The name is the kind's identity | preserve | The name is still the map's key. Kinds that are not edited are sent back unchanged. Changing a name still changes its key. | crates/core/src/config.rs:26-29; crates/core/src/output.rs:126-137; crates/daemon/src/owner.rs:618-634; crates/agents/src/prompt.rs:190-200 |
| dashboard/src/app/settings/sections.tsx:Object.fromEntries | Two entries with the same name | transform | The form refuses an exact repeat, after trimming, before it builds the map (AC4). Kinds with both fields blank are skipped, and other blank names are refused, so no two kinds end up under the empty name. | dashboard/src/app/settings/sections.tsx:712-716; crates/server/src/settings.rs:167,250-254 |
| crates/core/src/config.rs:check_shape/person_reviews | Why a kind is refused, and where that text appears | preserve | `check_shape`, its messages and its `person_reviews` key stay. It still guards `config.toml` and the API. The form shows its own refusals first. A server refusal under `person_reviews` shows under the buttons, because that key is not in `fields` (AC7). The message for a hand-edited blank name is outside the outcome (Design Boundaries). | crates/core/src/config.rs:539-554; crates/server/src/settings.rs:72,336-338; dashboard/src/app/settings/SettingsView.tsx:71-76; crates/daemon/src/lib.rs:397; docs/design/distribution-design.md:310 |
| dashboard/src/components/SettingRow/SettingRow.tsx:refusal-focus | Focus after a refused save in a form with several fields | transform | SettingRow moves focus when a save is refused, not when it renders again (Selected Design 4; AC5). | dashboard/src/components/SettingRow/SettingRow.tsx:145-151; dashboard/src/app/settings/sections.tsx:162; dashboard/src/app/settings/LinesSetting.tsx:59; dashboard/vite.config.ts |
| dashboard/src/components/SettingRow/SettingRow.tsx:changed | Telling the owner that an unsaved change was discarded | transform | The form's children also receive `changed`. Remove calls it when the kind has text in either field; Add never does (Selected Design 5; AC6). | dashboard/src/components/SettingRow/SettingRow.tsx:195-196; dashboard/src/app/settings/SettingsView.tsx:46-56; docs/ui-spec/oven-spring-ui-spec.md:412; dashboard/e2e/settings.fixture.e2e.test.ts:63-84 |
| dashboard/src/components/SettingRow/SettingRow.tsx:keyboard | Keyboard use and focus | transform | With none saved, one blank kind gives the opening focus a Name. The form moves focus after Add and Remove (Selected Design 3; AC1, AC6). Enter in Name uses SettingRow's native submit. | dashboard/src/components/SettingRow/SettingRow.tsx:65-74,113-115,190-206; docs/ui-spec/oven-spring-ui-spec.md:638 |
| docs/ui-spec/assets/person-reviews/prototype.html:authority | What the prototype governs | preserve | The build follows the prototype's layout, spacing and on-screen words, except where the UI Spec says otherwise. The UI Spec lists the parts that are not the product. Its three sections now name this prototype. | Observed: sources/answers/GH-18-spec-76.md ("Binding"); sources/answers/GH-18-prototype-77.md (approved, no message); docs/ui-spec/oven-spring-ui-spec.md § Design Source, § Prototype Management, § External Resources Used |
| docs/ui-spec/assets/person-reviews/prototype.html:kindGroup | Form layout and words | transform | The form is built to these measurements and words (Main Components, PersonReviewsRow; AC8). | Observed: docs/ui-spec/assets/person-reviews/prototype.html kindGroup, personReviews and the CSS under "New in GH-18"; computed styles read in a browser at the default viewport in the prototype's Changing the saved kinds state |
| dashboard/src/app/settings/sections.tsx:PersonReviews | The closed row | preserve | The look, the "None" text and the two lines under the name stay. Only where the name and description come from changes: directly from `config.person_reviews`. | Observed: dashboard/src/app/settings/sections.tsx:685-719; LinesSetting.tsx:45-57; docs/ui-spec/assets/person-reviews/prototype.html personReviews; docs/ui-spec/oven-spring-ui-spec.md:418 |
| docs/ui-spec/assets/person-reviews/prototype.html:openForm-save | Opening, blank kinds and saving | transform | The form opens, trims, skips blank kinds and allows saving no kinds as the prototype does (Selected Design 2 and 3). `Object.entries` still sets the order on screen. | Observed: docs/ui-spec/assets/person-reviews/prototype.html openForm, save and the keydown handler; in the browser, removing both kinds and saving showed "None". dashboard/src/components/SettingRow/SettingRow.tsx:155-163,191-199; crates/core/src/config.rs:29 |
| docs/ui-spec/assets/person-reviews/prototype.html:check | Errors and their words | transform | The form applies the UI Spec's four refusals, in its order and with its words. The category names come from the Settings response (Selected Design 1 and 2; AC3, AC4). | Observed in the browser in the missing, same and reserved states: the texts, and focus on the first invalid control; docs/ui-spec/assets/person-reviews/prototype.html check |
| crates/core/src/config.rs:person_reviews-check | What the server can report | transform | The form finds every refusal before it builds the map. The response carries the category names, so the reserved-name refusal shows with the others. The save request and `check_shape` stay (Selected Design 1 and 2). | Observed: crates/core/src/config.rs:539-555; crates/server/src/settings.rs:68-76,167,250-254,336-338; crates/core/src/output.rs:99-106,126-131; dashboard/src/api/types.gen.ts:40; dashboard/src/app/settings/sections.tsx:712-717 |
| dashboard/src/components/SettingRow/SettingRow.tsx:refusal-focus | Focus after a refused save | transform | The same correction as the codebase row for this effect (Selected Design 4; AC5). | Observed: dashboard/src/components/SettingRow/SettingRow.tsx:146-150 depends on [reasons, fields]; LinesSetting.tsx:59 and dashboard/src/app/settings/sections.tsx:162,588,890 pass a new array on render. Observed in Storybook's EscalationOff story: after 0 was refused, a script focused Cancel, then changed the draft without focusing the field; focus moved to the invalid input. Inferred for the new form |
| dashboard/src/components/SettingRow/SettingRow.tsx:reasons-routing | Where a refusal shows | transform | `fields` covers every id given out since the form opened, so a removed kind's refusals are neither shown under the buttons nor moved to another kind. `person_reviews` and other keys are not in `fields` and still show under the buttons (Selected Design 3; AC7). | Observed: dashboard/src/components/SettingRow/SettingRow.tsx:124-129,145-151,155-163,209-213; SettingsPage.tsx:44-53 |
| dashboard/src/components/SettingRow/SettingRow.tsx:unsaved-change | Noticing an unsaved change | transform | The same correction as the codebase row for `changed` (Selected Design 5; AC6). | Observed: dashboard/src/components/SettingRow/SettingRow.tsx:24-27,32-35,48-57,195-196; SettingsView.tsx:44-52,89-99; docs/ui-spec/assets/person-reviews/prototype.html remove and goTo; the notice read in the prototype's Left Merging state (which sets the change itself). Inferred from those handlers: clicking Remove reports no change |
| docs/ui-spec/assets/person-reviews/prototype.html:focus | Focus when opening, adding and removing | transform | Opening, Save and Cancel keep SettingRow's focus. Add and Remove get the UI Spec's focus (Selected Design 3; AC1, AC6). | Observed in the browser: removing the first of two kinds focused the remaining kind's Name, and removing the last focused Add. Observed in code: docs/ui-spec/assets/person-reviews/prototype.html add, remove, close and the Change handler; dashboard/src/components/SettingRow/SettingRow.tsx:59-73,101-123; SecretSetting.tsx:40-49 |
| dashboard/biome.json:kind-group | Grouping and accessible names | transform | Each kind is a `fieldset` named by its title through `aria-labelledby`, with the browser's default styles reset. No lint suppression is needed. | Observed: docs/ui-spec/assets/person-reviews/prototype.html kindGroup and field; Field.tsx:21-51; Choices.tsx:29 and Choices.module.css .group. Biome was run on two temporary components, since deleted: div role="group" fails lint/a11y/useSemanticElements, and fieldset with aria-labelledby passes |
| dashboard/src/components:reuse | Reusing components and styles | transform | SettingRow, Field and Button are reused. LinesSetting loses only `show`; its other callers do not change. `secretAction` is renamed `startAction`, and Add uses it too. | Observed: SettingRow.module.css, Field.module.css, Button.module.css, Settings.module.css:106-108; docs/ui-spec/assets/person-reviews/prototype.html CSS; LinesSetting callers at dashboard/src/app/settings/sections.tsx:552,688,725,745 |
| docs/ui-spec/assets/person-reviews/prototype.html:responsive | Narrow widths and dark theme | preserve | The form is one column at every width, uses existing tokens and adds no breakpoint (AC8). | Observed: the prototype's missing state in the dark theme at a 320px window (305px client width): scrollWidth 305, errors and hints wrap, and Remove stays at the end of its title line. SettingRow.module.css, Settings.module.css and App.module.css breakpoints |
| docs/GUIDE.md:person-reviews-example | Other text and generated files | transform | GUIDE.md's Settings example changes. Its `config.toml` example, the event label and AC-069 stay. `types.gen.ts` gains the new response field. | Observed: docs/GUIDE.md:217,324-326; dashboard/src/lib/vocabulary.ts:831; dashboard/src/api/types.gen.ts; docs/prd/merge-gate-prd.md:29 |
| dashboard/src/app/settings/SettingsView.stories.tsx:PersonReviews | Existing tests | transform | The PersonReviews story changes, and the tests in Verification Strategy are added. The integration test keeps its current assertions and gains one for the names. The config unit test stays. | Observed: SettingsView.stories.tsx:91-115; dashboard/e2e/settings.fixture.e2e.test.ts (unsaved-change test); crates/cli/tests/dashboard_int.rs:1843-1888; crates/core/src/config.rs:777-797; docs/ui-spec/oven-spring-ui-spec.md § Golden States (no test suites were run) |

## Design

### Change Impact Map

```yaml
Change Target: the "Changes a person reviews" row in Settings
Direct Impact:
  - PersonReviewsRow (new), sections.tsx, LinesSetting (show), Settings.module.css, SecretSetting (class name)
  - SettingRow (when refusal focus moves; a second argument for children)
  - Approval::built_in, Settings.factory_categories, types.gen.ts, the settings fixture
Indirect Impact:
  - Every row with `fields`: focus moves on each refused save, and no longer on a later render
  - GET /settings and the response to a settings save gain one field
No Ripple Effect:
  - config.toml, GeneralSection, check_shape and its messages
  - Agent prompts, owner messages, issue records and the merge gate
  - The other LinesSetting rows, and the settings setup writes
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `Settings` response | + `factoryCategories: Approval[]` | No | An added field; the dashboard ships in the same binary |
| `SettingRow` `children(reasons)` | `children(reasons, changed)` | No | Callers that take one argument still type-check |
| `LinesSetting` `show?` | Removed | No | Its only caller stops using LinesSetting |
| `BUILT_IN` (private) | + `Approval::built_in() -> Vec<Approval>` (public) | No | An addition; it reads `BUILT_IN` |

### Architecture Overview

The form checks what only separate entries can show: which kind and field has a problem, and which names repeat. The server still decides what the configuration may hold, from any source. Core still defines the category names, and the server sends them in the Settings response.

### Data Flow

```
BUILT_IN -> Approval::built_in() -> Settings.factoryCategories ------------+
config.person_reviews (map) -> Object.entries -> draft kinds (id, name, description)
Save -> trim -> skip kinds with both blank -> refusals(kinds, factoryCategories)
  any  -> Reasons by kind id -> SettingRow -> Field errors; nothing is sent
  none -> Object.fromEntries -> general(config, { personReviews }) -> PUT /settings/general
       -> apply_general (trims) -> check_shape -> GitHub check -> config.toml
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| The row in Merging | `sections.tsx:PersonReviews` | LinesSetting and `namedLine` | `PersonReviewsRow` | Direct replacement | Stories that render `SettingsView` |
| Category names | `settings.rs:state` | N/A | `factory_categories: Approval::built_in()` | Direct addition | `dashboard_int.rs`, through the API |
| Refusal focus | `SettingRow.tsx:save` | An effect on `[reasons, fields]` | Focus after the refusal renders, inside `save` | Direct replacement | Refused stories, existing and new |
| Unsaved change from a button | `SettingRow.tsx`, form children | Form events only | Form events, and `changed` | A second argument | Settings e2e |

### Main Components

#### PersonReviewsRow

- **Responsibility**: the closed row, the draft, the form's refusals, and focus after Add and Remove. The group for one kind is a component in the same file.
- **Interface**: `{ what: string; saved: Record<string, string>; factoryCategories: readonly Approval[]; onSave: (kinds: Record<string, string>) => Promise<Reasons> }`. `saved` uses the generated type of `config.person_reviews`. `sections.tsx:PersonReviews` chooses `what` by who merges, as today, and passes the rest. The new file does not import `sections.tsx`, so there is no import cycle.
- **Markup**: SettingRow's children are one wrapper `div` around the kinds, then the Add button. The wrapper stays when there are no kinds, as in the prototype. Each kind is a `fieldset` whose `aria-labelledby` points to its title's id (`useId`). Its first line holds the title "Kind <n>" and Remove (`Button variant="link"`, named "Remove kind <n>"). Below it are a Name `Field` with a text `input`, and a Description `Field` with a `textarea` of `rows={2}`. Both controls use `controlClass`. The hints and button text are the prototype's.
- **Styles** (`Settings.module.css`): the prototype's `.kind`, `.kind + .kind`, `.kind-head` and `.kind-title` rules. `.kind` also sets `margin: 0; padding: 0; border: 0; min-width: 0`; the `.kind + .kind` selector is more specific, so its margin, padding and divider still apply. Add uses `startAction` (`justify-self: start`), the new name for `secretAction`, which SecretSetting keeps using under that name.
- **Dependencies**: SettingRow, Field, Button, `flushSync`

#### SettingRow

- **Responsibility**: unchanged: opening, saving, refusals, focus and reporting changes for one row
- **Interface**: `children?: (reasons: Reasons, changed: () => void) => ReactNode`. `changed` tells the row about a change that fires no form event.
- **Dependencies**: adds `flushSync`

### Selected Design

1. **Category names.** `Approval::built_in()` returns the categories in `BUILT_IN`. `Settings` gains `factory_categories: Vec<Approval>`, filled in by `state` and documented as the names the owner's kinds cannot use. It serializes as strings, and TypeScript sees `Array<Approval>`. Like the existing check, the form compares the trimmed name exactly, including case.
2. **Values and checks.** The summary maps `Object.entries(saved)` straight to `<b>{name}</b>: {description}`, in that order, or shows "None" in muted text. On save, the form trims both values of each kind, keeping its id, and skips kinds with both blank. A pure function, `refusals`, goes through the rest in form order with a set of the names seen so far. Name gets the first of missing, factory category or repeat that applies. Description is checked on its own. It returns `Reasons` with the keys `name-<id>` and `description-<id>`. If there are any, `onSave` returns them without sending the request. Otherwise it sends `Object.fromEntries` of the names and descriptions.
3. **Draft and ids.** One state value holds `{ next, kinds: { id, name, description }[] }`. `onOpen` creates it from the saved kinds, or from one blank kind, giving out ids from 0; `next` is the next id to give out. Add uses `next` and increases it, and Remove leaves it alone, so no id is used twice while the form is open. The ids are the React keys. `fields` lists both keys for every id below `next`, so it covers removed kinds too: their reasons stay in SettingRow, but nothing shows them. "Kind <n>" comes from the kind's position, not its id. Add and Remove update the draft inside `flushSync` and then move focus. A ref on the wrapper finds the Name inputs, which are its only `input` elements. Add focuses the last one. Remove focuses the one now at the removed position, else the one before it, else the Add button, through its own ref.
4. **Refusal focus.** The effect on `[reasons, fields]` goes. When a save is refused, `save` calls `flushSync(() => setReasons(refused))`. If any refused key is in `fields`, it then focuses the form's first `[aria-invalid="true"]` control. Focus therefore moves once for each refused save, whatever renders later. A save that succeeds or throws is handled as today.
5. **Unsaved changes.** SettingRow passes its children a `changed` function that calls `editing.changed?.()`, as its form events do. Remove calls it when the removed kind's name or description is not empty, before trimming, as the prototype does. Nothing resets the mark within the form, so removing a blank kind does not clear an earlier change.
6. **What goes.** `namedLine` and LinesSetting's `show` go. LinesSetting always shows a value as `<code>`.

The added design surfaces:

- **Addition**: `Settings.factoryCategories`, with `Approval::built_in()`
  - **Current evidence**: under UI Spec, Refusals, a factory category name is refused under its own Name, together with every other refusal, using the product's names. `check_shape` enforces this rule on the same names.
  - **Lower-surface insufficiency**: the server's refusal comes one at a time and does not say which kind it is about. `CATEGORIES` in the dashboard lacks `factory-configuration`. A list written into the form would be a second definition of `BUILT_IN`.
  - **Subtraction result**: without it, a reserved name is refused only after the other refusals are corrected, and not under its field. That breaks the prototype's on-screen result, which the owner made binding and the UI Spec keeps.
- **Addition**: the form's checks (`refusals`), alongside `check_shape`
  - **Current evidence**: FR2; UI Spec, Refusals
  - **Lower-surface insufficiency**: the map has already lost repeated names and which kind each entry was. Sending a list would need a new request type, a server check by position and the conversion to a map, and `check_shape` would still be needed for `config.toml`.
  - **Subtraction result**: without them, a missing name gets the factory-category message, which does not say it is missing (FR2), and the last of two kinds with the same name silently replaces the other.
- **Addition**: the `PersonReviewsRow` file, its group component and its draft state
  - **Current evidence**: FR1; the binding prototype
  - **Lower-surface insufficiency**: LinesSetting edits one text value and serves rows with one value per line. Adding pairs to it would give it two modes. `sections.tsx` already leaves the larger editors to their own files.
  - **Subtraction result**: without the draft and groups, there are no separate fields (FR1). Without ids that are never reused, a removed kind's refusal could move to another kind, against UI Spec, Refusals.
- **Addition**: the `changed` argument
  - **Current evidence**: UI Spec, Interaction Definition: removing a kind with text is an unsaved change
  - **Lower-surface insufficiency**: a button click fires no `input` or `change` event. Sending a fake one would hide what it means, and exporting the editing context would expose more than this one call.
  - **Subtraction result**: without it, a removal can be lost with no notice, against UI Spec, SettingRow and PersonReviewsRow.

Selected Design 4 replaces an effect and adds no surface.

### Data Contracts

#### Settings response

```yaml
Contract: GET /api/v1/settings, and the response to PUT /api/v1/settings/{section}
Input:
  Type: unchanged
Output:
  Type: Settings + factoryCategories (Approval[], as strings)
  Guarantees: every name in BUILT_IN, whatever the configuration holds
  On Error: unchanged
Invariants:
  - A name is in factoryCategories exactly when Approval::of does not read it as Named
```

#### PersonReviewsRow save

```yaml
Contract: PersonReviewsRow onSave
Input:
  Type: draft kinds { id, name, description }
  Preconditions: none; the draft may hold blank, reserved and repeated names
  Validation: refusals, after trimming and skipping kinds with both fields blank
Output:
  Type: Record<string, string>, from name to description
  Guarantees: names are unique, not blank and not in factoryCategories; descriptions are not blank; an empty record saves no kinds
  On Error: Reasons keyed name-<id> or description-<id>, and no request; otherwise the server's reasons
Invariants:
  - The request replaces every saved kind and leaves the other general settings as they are
  - The server trims and checks the map again
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| name and description | saved settings → form → `PUT /settings/general` | preserved; trimmed on save | `"personReviews": {"<name>": "<description>"}`, with line breaks in JSON escapes | `GeneralSection.person_reviews: BTreeMap<String, String>` | Never joined or split; a kind with both blank is dropped |
| name and description | server → `config.toml` | preserved | `[person_reviews]` table, from name to description | `Config.person_reviews`, then `check_shape` | Unchanged |
| `factoryCategories` | server → dashboard | preserved | JSON array of strings: `["schema", "external-connection", "infrastructure", "ci", "external-contract", "factory-configuration"]` | Generated type `Array<Approval>`; exact string match | Order has no meaning |

### State Transitions and Invariants

The states and transitions are in the UI Spec's State x Display Matrix and Interaction Definition. These rules hold in the implementation:

```yaml
System Invariants:
  - Every kind's id is below `next`, and no id is given out twice while the form is open
  - SettingRow's reasons are the only copy of the refusals; the draft holds none
  - Refusal focus moves only when a save is refused
  - Adding a kind, or removing one with no text, never marks a change
```

### UI Error State Design

| Component / Screen | Loading | Empty | Error | Partial |
|-------------------|---------|-------|-------|---------|
| PersonReviewsRow | "Saving…" on the button, as SettingRow does | "None" when closed; one blank kind when opened; only Add and the form's buttons once every kind is removed | Form refusals under their fields; any other reason under the buttons, as an alert | N/A: the form saves all kinds or none |

### Client State Design

| State Category | State | Management Method | Sync Strategy | Reset/Clear Behavior |
|---------------|-------|-------------------|---------------|----------------------|
| Server state | Saved kinds, `factoryCategories` | `SettingsPage` | Replaced by the response to each save | - |
| Temporary state | `{ next, kinds }` | `useState` in PersonReviewsRow | Sent on Save | Created again by `onOpen`; its edits are dropped on Cancel or on leaving the section |
| Temporary state | Refusals | SettingRow `reasons` | Replaced by each refused save | Cleared on Change, Cancel and a successful save |

### UI Action - API Contract Mapping

| UI Action | API Endpoint | Request | Response | Error Contract |
|-----------|-------------|---------|----------|----------------|
| Save, nothing refused by the form | `PUT /api/v1/settings/general` | `GeneralSection`, unchanged | `Settings` | Server reasons under the buttons |
| Save, refused by the form | None | - | - | Reasons under their fields |

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Validation (form) | A missing, reserved or repeated name; a missing description | `refusals` | The owner corrects or removes the kind and saves again | Every reason at once, each under its field |
| Validation (server) | A value the form accepts and `check_shape` refuses | 400 with `person_reviews` | Save again after a correction | The server's reason under the buttons; the form stays as entered |
| External / infrastructure | The GitHub check or the request fails | As today | Save again | As today, under the buttons |

## Implementation Plan

### Implementation Approach

**Selected Approach**: One vertical slice, with the shared SettingRow correction first
**Selection Reason**: The form depends on that correction, and it affects every row with `fields`. The rest is one row with no migration.

### Technical Dependencies and Implementation Order

1. **SettingRow focus, with the form's draft and checks**
   - Technical Reason: this shows the riskiest premise first: that the owner can type in a later field while refusals show.
   - Prerequisites / Dependent Elements: the missing-part, repeated-name and id rules need no server change. This step includes the early verification point.
2. **Category names from core to the form**
   - Technical Reason: the reserved-name refusal needs the response field.
   - Prerequisites / Dependent Elements: add `built_in` and the response field, regenerate the types, and update the fixture before the form uses them.
3. **Add and Remove focus, unsaved changes, appearance and removals**
   - Technical Reason: these complete the form. Then remove `namedLine` and `show`, and rename `secretAction`.
   - Prerequisites / Dependent Elements: item 1.
4. **Documents**
   - Technical Reason: they describe the finished behavior.
   - Prerequisites / Dependent Elements: items 1 to 3. In `docs/GUIDE.md`, the Settings sentence becomes: "Under Merging in Settings, give each kind a name and a description in your words, for example the name `payments` and the description `changes to how prices, discounts or refunds are calculated`." Its `config.toml` example stays. In `docs/design/owner-interface-design.md`, the `/settings` row gains `factoryCategories`, described as the factory's own category names, which the owner's kinds cannot use. In `docs/design/distribution-design.md`, two statements are corrected to match `check_shape`. In Main Components, Configuration, the sentence on held categories becomes: "The categories `[held]` takes are `schema`, `external-connection`, `infrastructure`, `ci` and `external-contract`; any other name there is an error. Any other kind of change is described under `[person_reviews]`, whose names cannot be one of those five or `factory-configuration`, which is always held." In Data Contracts, Configuration, "person_reviews names are not held categories and each has a description" becomes "person_reviews names are neither the held categories nor factory-configuration, and each has a description". In the UI Spec's Reuse Map, the PersonReviewsRow note drops what SettingRow does "Today" and the sentence leaving the correction to the Design Doc, and says that SettingRow moves focus once for each refused save and gives its form's children a way to report a change.

### Migration Strategy

None. The stored kinds and the request keep their shape.

## Security Considerations

- **Authentication & Authorization**: no new entry point. The settings routes keep their current protection (AC-055).
- **Input Validation**: `apply_general` and `check_shape` still check every save, and `check_shape` still checks the file. The form's checks only help the owner. React escapes names and descriptions when it shows them.
- **Sensitive Data Handling**: `factoryCategories` is a fixed list with no owner data. Nothing new is logged.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| `save` in the stories | Yes | It is the API boundary. `SettingsView`, the row, SettingRow and Field stay real |
| API in the settings e2e | Yes, the existing fixture API | The test is about the built app's navigation and layout |
| Server and configuration in `dashboard_int.rs` | No; only the connection checks are replaced, as today | It proves the real response and save |

### Data Layer Testing Strategy

N/A: there is no database. The existing integration test reads `config.toml` after a save.

### Integration Verification Points

- The six names reach the dashboard through the real settings API.
- The row works inside `SettingsView`, where the unsaved-change mark is kept.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: AC1 to AC8 hold, and kinds the owner did not edit keep their names and descriptions.
- **Verification method**: the tests below, `pnpm run check:all` (which runs the visual comparison) and the Rust quality gate.
- **Verification timing**: the early verification point before implementation item 2, each test with the behavior it proves, and the comparison once item 3 is done.

| Claim | Proof |
|-------|-------|
| AC1, AC2: adding and keeping kinds | Rewrite the `PersonReviews` story. Start from three kinds: `payments` as in the fixture, one with a colon in its name, and one with a line break in its description. Check the closed row, add `auth` as the current story does, save, and compare the whole request. |
| AC1, AC6: no kinds, Enter and focus | A story with none saved. Check the opening focus. Remove the blank kind and check that focus is on Add, then add two kinds and check focus after each. Fill in the first and leave the second blank, then press Enter in the first Name. Only the first kind is sent. |
| AC1, AC6: removing every kind | A story with three saved kinds. Remove the middle one, then the last, then the only one left, and check the new titles and the focus after each. Save sends an empty map. |
| AC3, AC5, AC8: a missing part | The golden state 17 story, in both themes for its axe checks. Check that both texts are visible, and check the accessible descriptions, that nothing was sent, and that focus is on the first Description. Type several characters in the second Name: they all land there, and both refusals stay. Then clear that Name and save again: focus returns to the first Description, so the story ends in golden state 17. |
| AC4, AC7: every rule, and removal | One story whose save has a missing name, a missing description, a category name that only the story's Settings response carries, a repeated name and a name that differs only in case. Check each text under its field, and no refusal for the case difference. Remove one refused kind: its refusal is gone, the others stay with their kinds, and there is no alert. Correct the rest, save, and have `save` return `{ person_reviews: … }`: that reason shows under the buttons, and the form stays as entered. |
| AC4: the names come from the product | `dashboard_int.rs`: in `what_a_person_reviews_and_the_agreements_and_knowledge_folders_are_saved_from_settings`, compare `factoryCategories` in the successful save's response with the six names written out in the test. |
| AC6: the unsaved-change notice | Settings e2e: removing a saved kind and leaving shows the notice; adding a blank kind, removing it and leaving does not. Today's typed-change test stays. |
| AC8: appearance and 320px | Settings e2e: the cases under Visual comparison. Golden state 16 is also a story, for its axe checks; the golden state 17 story above covers that state's. |

SettingRow's existing `Refused` story and the EscalationOff story must still pass. They check refusal focus in forms with one field.

### Early Verification Point

- **First verification target**: the golden state 17 story's interaction steps, with the corrected SettingRow and the form's missing-part checks
- **Success criteria**: after the refused save, focus is on the first Description. Every character typed in the second Name lands there while both refusals still show. A second refused save focuses the first Description again.
- **Failure response**: do not start item 2. If only the `flushSync` timing fails, use the alternative in Risks and Mitigation and run the story again. If SettingRow still cannot keep focus where the owner types, revise Selected Design 4 in this document before going on.

### Visual comparison (binding prototype)

One parameterized test in `settings.fixture.e2e.test.ts`, following the open Error notices row's comparison in `events.fixture.e2e.test.ts` (test 15). Its font loading, text and box measurement, and 1px comparison move to `support.ts`, so there is one copy.

- **Reference**: `docs/ui-spec/assets/person-reviews/prototype.html`, opened from its repository path, with Show and Who merges set as below. The test loads the dashboard's bundled Hanken Grotesk file into it, as test 15 does.
- **Subject**: the production bundle at `/settings/merging` under the fixture API, with `person_reviews` and `merge.by` set for the case. "Two kinds" are the prototype's `SAMPLE`.
- **Conditions**: both pages are in the same Playwright browser, with the same viewport and emulated color scheme. Measure after `document.fonts.ready` on both.

| Case | Prototype: Show; Who merges | Product | Viewport, theme |
|------|-----------------------------|---------|-----------------|
| Closed, kinds saved | Two kinds saved; The factory | Two kinds saved | 1280×800, light |
| Closed, owner merges | Two kinds saved; You | Two kinds saved, `merge.by` is `owner` | 1280×800, light |
| Closed, none saved | No kinds saved; The factory | None saved | 1280×800, light |
| Golden state 16 | Changing the saved kinds; The factory | Two kinds saved; press Change | 1280×800, light |
| Golden state 17 | A name missing, and a description missing; The factory | None saved; enter the prototype's `REFUSED.missing` values and press Save | 320×800, dark |

- **Compared**: the row's visible text, with whitespace normalized, and the values in its fields. Also the row's width and height, and the position from the row's top left, width and height of each of these that the case shows:
  - the row's name, the line under it, each summary line (or "None"), and Change when the row is closed;
  - each kind's group, title, Remove, and each field's label, hint, control and error;
  - Add, Save, Cancel and "Applies from the next run."
- **Pass**: the text and values are equal, the same parts are present, and every position and size is within 1px. A failure names the case, the part and both values. The 1px limit is the events comparison's; it catches a lost 3px gap between summary lines. The UI Spec's exceptions do not change the words or boxes in these cases, so nothing else is exempt.
- **320px**: in the product's golden state 17, the document's `scrollWidth` is not greater than its `clientWidth`.

### Output Comparison

- **Comparison input**: the current story's case: `payments` saved as "How customers are charged or refunded", the owner adding `auth` with "sign-in, sessions and who may see what", and the same other general settings. The rewritten story also has two saved kinds the old form can change: one with a colon in its name and one with a line break in its description.
- **Expected output fields**: the whole `general` request. `payments`, `auth` and the other general settings have the values the current story expects. The two extra kinds keep their saved values, which the old form does not guarantee (AC2).
- **Diff method**: the rewritten `PersonReviews` story compares the whole request with values written out in the story. Its `payments`, `auth` and other general values are copied from the current story's expectation.
- **Transformation pipeline coverage**: the story covers saved map → form → request map, which replaces the steps that joined and split lines. The existing integration test covers request map → trimming → `check_shape` → TOML, and this change leaves those steps alone.

## Design Boundaries

- **Intentional limitations**:
  - `check_shape` keeps its messages. A blank name written by hand in `config.toml` still gets the factory-category message in the Settings banner, or when another row is saved. The outcome covers kinds entered in this form, and the form reports a missing name itself.
  - Several kinds can no longer be pasted as lines of text. Each has its own fields, and one save still covers them all.
  - No shared component for repeated fields is added, because only this row repeats a group.
- **Existing extension points used**: SettingRow's `onOpen`, `onSave`, `fields` and `children`, used by PersonReviewsRow

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| `flushSync` from `react-dom` does not apply a state update before it returns, so the next line cannot focus what the update rendered | Medium | Low | The early verification story shows it for a refusal, and the Add and Remove stories show it for the draft. If it fails, keep the same focus rules and move focus in an effect that runs once for each refused save, Add or Remove, as SecretSetting does after its switch |
| Enter in Name does not submit SettingRow's form, or a `fieldset` does not take the prototype's grid layout | Low | Low | The first-kind story presses Enter, and the comparison shows the layout. If Enter fails, correct the form's native submit. If the grid fails, put it on a `div` inside the `fieldset`; the group and its name stay the same |

## References

- GH-18: https://github.com/shinpr/ovenspring/issues/18
- Requirements record: `outputs/20261201-152058-requirements-GH-18.json`
- Codebase analysis: `outputs/20261201-152243-codebase-analysis-GH-18.json`
- UI analysis: `outputs/20261201-153922-ui-analysis-GH-18.json`
