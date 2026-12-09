# Tracker Issue Images Design Document

## Overview

Today the issue snapshot agents read (`sources/issues/<key>.md`) copies the description and comments as they are, so an image someone put in a GitHub or Linear issue reaches the agents only as a link that needs the tracker's sign-in. With this design, when intake writes a snapshot, the daemon downloads each image uploaded to the tracker's own upload host through the tracker's own access (Linear: its key on the upload; GitHub: a signed URL its Markdown API gives for the upload, which works for classic, OAuth and fine-grained tokens), stores it under `sources/issues/<key>/`, and adds a markdown image reference with its local path after the description or comment that holds it. This is the pattern GH-163 merged for Slack replies (`owner.rs:owner_text`/`stored_image`), applied to the tracker, for the ordinary case only.

## Background and Context

### Prerequisite Documents

- `docs/prd/oven-spring-product-wide-prd.md`: AC-072/AC-073, issue text the filter drops is removed from intake so no agent reads it. Images are issue content, so they are removed with the snapshot.
- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: images are state files under `sources/`, outside the repository.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: the daemon holds the tracker credentials; agents hold none, so the daemon downloads.
- `docs/design/slack-reply-images-design.md`: the merged pattern reused here: four viewable types accepted by leading bytes, stored under `sources/`, referenced as `![image](<absolute path>)`; a failed download is logged and the text goes on without it. Its Assumed Behaviors record that every supported agent CLI opens these four types from `sources/`.
- `docs/design/issue-filter-design.md`, `docs/design/issue-tree-intake-design.md`, `docs/design/issue-record-lifetime-design.md`: when a snapshot is written and removed. This design keeps those moments and adds the issue's image folder to them.

### External Resources Used

| Resource | Feature-specific identifier | Notes |
|---|---|---|
| GitHub uploads | `https://github.com/user-attachments/assets/<id>` in issue text | Never fetched directly: a fine-grained token cannot download it on a private repository (python-github-backup README, "About Attachments", https://github.com/josegonzalez/python-github-backup). |
| GitHub Markdown API | `POST https://api.github.com/markdown` with `{"text": "![](<link>)", "mode": "gfm", "context": "<owner>/<repo>"}` | Sent with the tracker's GitHub token as every other GitHub API call. The returned HTML's `<img src>` is a signed `https://private-user-images.githubusercontent.com/...?jwt=...` URL, valid about 5 minutes. A fine-grained token needs Contents read for the signing (same README), which Oven Spring's fine-grained setup already requires (`docs/GUIDE.md`, GitHub, Contents read and write). |
| GitHub signed images | `https://private-user-images.githubusercontent.com/` | GET with no authorization header; answers the image directly. |
| Linear uploads | `https://uploads.linear.app/...` | GET with the Linear key in the `authorization` header, formed as `Linear::query` forms it (`lin_api_` as is, otherwise `Bearer`). |

### Requirement Convergence

- **Outcome**: When someone puts images in an issue on Linear or GitHub Issues, the agents working on it can open them, so the owner is not asked to share them again in another way.
- **Non-Goals**: None stated in the issue. The owner's PR #170 review (`review-6250708990`): "Start over from the design. Build only what this issue's outcome needs, for the ordinary case, with nothing for rare cases." The GH-163 answer (`sources/answers/GH-163-spec-144.md`) says the same: "From now on, skip edge cases like being unable to read something yourself."
- **Left open by the owner**: None. Asked for further examples (`sources/answers/GH-162-spec-143.md`), the owner answered: "Proceed. Don't ask me for work on a guess."

### Standards and Assumptions

#### Applicable Standards
- [x] `cargo fmt`, `cargo clippy` (workspace lints, no `unwrap`/indexing in production code), `cargo test` `[explicit]` - Source: `Cargo.toml` `[workspace.lints]`, `.github/workflows/`
- [x] Integration tests drive the daemon through `crates/cli/tests/support/recording.rs` (`RecordingTracker`); adapter contracts through `crates/integrations/tests/tracker_contract.rs` with a recorded transport `[implicit]` - Evidence: those files on main - Confirmed: Yes

#### Assumed Behaviors
- [x] GitHub's Markdown API, given an upload link and the repository as `context`, returns HTML whose `<img src>` is a signed `private-user-images.githubusercontent.com` URL that serves the image with no credential, for an upload in a private issue's description and in its comment - Evidence: observed 2026-12-09 on private `shinpr/sandbox#96` (prepared by the owner, `GH-162-spec-141`) with the owner's `gh` OAuth token, the factory's default token (`docs/GUIDE.md`, GitHub): the description's `…7218d7521b4a` and the comment's `…11b91977dee7` uploads each came back signed and returned `200 image/png` with no authorization. The request names only the link, so where the image sits does not matter - Confirmed: Yes
- [x] The same route works for a fine-grained token with Contents read on a private repository, where a direct GET of the upload link does not - Evidence: python-github-backup README, "About Attachments": fine-grained tokens "cannot download attachments from private repositories directly"; the Markdown API "converts URLs to temporary JWT-signed URLs that can be downloaded"; "The token needs read access to contents for this". `docs/GUIDE.md` (GitHub) requires Contents read and write of a fine-grained token. Not observed by the factory with a fine-grained token (none is available to it) - Design effect: the GitHub download route; the direct upload GET is not used for any token - Confirmed: Yes (third-party documentation)
- [x] The Linear key reads `uploads.linear.app` images in the `authorization` header - Evidence: `sources/answers/GH-162-spec-141.md` (401 without, 200 `image/png` with) - Confirmed: Yes
- [x] Supported agent CLIs open local PNG/JPEG/GIF/WebP files under `<state>/sources/` - Evidence: `docs/design/slack-reply-images-design.md` Assumed Behaviors (merged, proven by its L1 check) - Confirmed: Yes
- [x] GitHub's editor writes an upload in a description and in a comment as `<img … src="https://github.com/user-attachments/assets/<id>" />` - Evidence: raw `body` of `shinpr/sandbox#96` and its comment, read 2026-12-09 - Confirmed: Yes
- [ ] Images pasted in Linear's editor appear as `![…](https://uploads.linear.app/…)` like the verified API uploads - Evidence: inference; same upload host. The owner declined further examples (`GH-162-spec-143`) - Design effect: Selected Design remains valid; an image in another form stays a link as today (Risks) - Confirmed: No

#### Quality Assurance Mechanisms
- [x] clippy/fmt/test as above — Covers: project-wide — Status: `adopted`

### Problem to Solve

`TrackerIssue::render` (`crates/integrations/src/tracker/mod.rs`) writes the description and comments verbatim. Tracker-uploaded images need the tracker's sign-in, which agents do not have, so they cannot see them and the owner is asked to share them again.

### Requirements

#### Functional Requirements

- FR1: An image uploaded to the tracker's own upload host and placed in an issue's description or a comment, as PNG, JPEG, GIF or WebP, is stored locally and referenced from that issue's snapshot right after the description or comment holding it.
- FR2: An issue's stored images are removed whenever its snapshot is removed.

#### Non-Functional Requirements

- **Network**: an image is downloaded once per issue while its file exists; later intake passes reuse it - Source: selected in Design Convergence (intake rewrites snapshots every 60 s poll, `crates/daemon/src/lib.rs` `tracker_poll`).
- **Size**: each tracker image GET sets its own read limit of 20 MiB, `image::MAX_BYTES` (GH-163's `slack.rs` `IMAGE_MAX_BYTES`, moved), the smallest ceiling the supported agent CLIs document for showing an image; the transport's 10 MiB default for other requests is unchanged - Source: `docs/design/slack-reply-images-design.md` (Assumed Behaviors; Fact Disposition, `http.rs:Response.body + Request`: GH-162 "sets its own larger limit on that request rather than lifting the default").

## Acceptance Criteria (AC) - EARS Format

- [ ] AC1 **When** intake writes the snapshot of a GitHub issue whose description holds `<img src="https://github.com/user-attachments/assets/A">` and whose comment holds `![shot](https://github.com/user-attachments/assets/B)`, both served as PNG, the system shall store each under `sources/issues/<key>/` with bytes equal to the download, and the snapshot shall hold the description text followed by `![image](<path of A>)`, and the comment text followed by `![image](<path of B>)`.
- [ ] AC2 **When** intake writes the snapshot of a Linear issue whose description holds `![x](https://uploads.linear.app/…)` served as JPEG, the system shall send the download with the Linear key in `authorization` and store it as `.jpg`.
- [ ] AC1a **When** the GitHub adapter is asked for an upload link, the system shall send one `POST /markdown` naming the link and the repository as `context`, then one GET to the returned signed `private-user-images.githubusercontent.com` URL with no authorization header; it shall send no request to the upload link itself.
- [ ] AC3 **When** an issue is written again on a later pass and a stored file exists for each of its image links, the system shall send no image request and the snapshot shall be the issue's current render with references to those existing files, so a change to any rendered field (title, URL, state, labels, blockers, description, comments) appears in it, and an unchanged issue gets a snapshot identical to the previous pass's.
- [ ] AC4 **If** a link in image syntax is not on the tracker's upload host (another host, or a non-image link to the upload host), **then** the system shall send no request for it and leave the text unchanged.
- [ ] AC5 **If** a tracker image download fails or its bytes are not PNG/JPEG/GIF/WebP, **then** the system shall log one `tracker-image-error` event for that link holding the issue key and a failure detail without the URL or response text, store nothing for it, and still write the snapshot with the other images. On the next pass the link is requested again, and once it succeeds the snapshot gains its reference.
- [ ] AC6 **When** the filter drops an issue, the issue closes outside a run, or its run's snapshot is removed, the system shall remove `sources/issues/<key>/` together with `sources/issues/<key>.md`.
- [ ] AC7 (ubiquitous) An issue without tracker images shall get a snapshot byte-identical to today's.

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/integrations/src/tracker/mod.rs` | `TrackerIssue::render`, `Tracker` trait |
| Existing | `crates/integrations/src/tracker/github.rs`, `linear.rs` | tracker adapters holding the credentials |
| Existing | `crates/integrations/src/channel/slack.rs` (`image_type`, `IMAGE_MAX_BYTES`), `channel/mod.rs` (`Image`) | GH-163's viewable-image check and size ceiling, to be shared |
| Existing | `crates/daemon/src/owner.rs` (`stored_image`) | content type → extension mapping, to be shared |
| Existing | `crates/daemon/src/intake.rs` (`intake_pass`, `forget_closed_sources`), `issues.rs` (`remove_run_snapshot`, `write_source`) | snapshot writes and removals |
| New | `crates/integrations/src/image.rs` | `Image`, `image_type` and `MAX_BYTES` (was `IMAGE_MAX_BYTES`) moved here from the channel |
| Existing | `docs/design/issue-filter-design.md` | Publication pass and Output Comparison name the unchanged `render()`; amended (Amended Merged Documents) |
| Existing | `docs/design/issue-tree-intake-design.md` | Tree rule (AC-088) criteria require today's snapshots and no per-issue request for intake; Fact Disposition keeps `render` unedited; amended (Amended Merged Documents) |

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `intake.rs:intake_pass` (three `write_source(issues/<key>.md, issue.render())` calls: admitted, failed filter, provisional) | where images are fetched and referenced |
| `intake.rs:intake_pass` drop branch, `intake.rs:forget_closed_sources`, `issues.rs:remove_run_snapshot` | the three snapshot removals |
| `intake.rs:poll_tracker` | tracker reads already run on the daemon loop; image downloads join them there |
| `overview.rs:open_issues` counts only `*.md` in `sources/issues`; `forget_closed_sources` finds keys by `<key>.md` | the count is unchanged; `forget_closed_sources` also finds a key by its `<key>/` folder, so images left without a snapshot (a failed removal, a write stopped before the snapshot) are removed on a later pass |
| `sprint.rs` sprint steps reference the `sources/issues` folder | planners reach images through the snapshots in it |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| snapshot-render | Issue snapshot agents read | transform | image references appended after the body holding them; no image, no change (AC7) | `tracker/mod.rs:render` |
| tracker-auth | Tracker authentication | preserve | downloads use each adapter's existing token and header form, daemon only | `github.rs`, `linear.rs:query` |
| snapshot-lifecycle | Snapshot lifecycle and intake trust boundary | preserve | images exist only where a snapshot is written and are removed in every removal of it | `intake.rs`, `issues.rs:remove_run_snapshot` |
| cli-image-open | Agent CLIs opening a local image | preserve | same four types and `sources/` placement as GH-163 | `slack-reply-images-design.md` |

## Design

### Change Impact Map

```yaml
Change Target: tracker issue snapshot publication
Direct Impact:
  - crates/integrations/src/image.rs (new): Image, image_type, MAX_BYTES, Image::extension
  - crates/integrations/src/channel/{mod.rs,slack.rs}: use crate::image (Slack's image GET keeps its 20 MiB limit through image::MAX_BYTES)
  - docs/design/issue-filter-design.md: Publication pass and Output Comparison amended
  - docs/design/issue-tree-intake-design.md: Tree rule (AC-088) criteria and the `render` rows amended
  - crates/integrations/src/tracker/mod.rs: image_links(text), Tracker::image, render(&stored)
  - crates/integrations/src/tracker/{github.rs,linear.rs}: Tracker::image (GitHub through POST /markdown, then the signed GET)
  - crates/daemon/src/intake.rs: publish_snapshot (fetch + write), removals through remove_snapshot
  - crates/daemon/src/issues.rs: remove_snapshot replaces remove_run_snapshot
  - crates/daemon/src/owner.rs: stored_image uses Image::extension
  - crates/cli/tests/support/recording.rs: RecordingTracker serves images
Indirect Impact:
  - sources/issues/<key>/ folders appear beside snapshots
No Ripple Effect:
  - filter input and its hash (encoded_input reads TrackerIssue, which is unchanged)
  - TrackerIssue::heading, tracker reads, comments and state writes, Slack image behavior
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `TrackerIssue::render(&self)` | `render(&self, stored: &BTreeMap<String, String>)` (link → absolute path) | Yes | callers pass the map; tests pass an empty map |
| `Tracker` trait | `+ fn image(&self, url: &str) -> Option<Result<Image, HttpError>>`, default `None` | No | default keeps other implementors compiling |
| GitHub API calls | `+ POST /markdown` (render only, no repository change) | No | same token and `call` path as the other GitHub calls |
| `channel::Image`, `slack::image_type`, `slack::IMAGE_MAX_BYTES` | `image::Image` (its type the closed `image::ImageType`), `image::image_type`, `image::MAX_BYTES` | Yes | every user imports `Image` from `image`; same value |
| `Daemon::remove_run_snapshot(key)` | `Daemon::remove_snapshot(key)` | Yes | all three removal sites call it |

### Selected Design

1. **Finding links** (`tracker/mod.rs`, pure): `image_links(text) -> Vec<&str>` returns, in text order, each URL that is the target of a Markdown image `![…](URL)` (up to the first whitespace or `)`) or the `src="URL"` of an HTML `<img …>` tag. Only image syntax counts, so videos and file links posted bare or as `[name](url)` are never downloaded.
2. **Downloading** (adapters): `Tracker::image(url)` returns `None` without a request unless `url` starts with the adapter's upload prefix (`https://github.com/user-attachments/assets/` for GitHub; `https://uploads.linear.app/` for Linear).
   - **Linear**: one GET of `url` with the `authorization` header `Linear::query` forms.
   - **GitHub**: one `POST /markdown` through the adapter's existing `call` (its token, `api.github.com`) with `{"text": "![](<url>)", "mode": "gfm", "context": "<owner>/<repo>"}`. From the returned HTML it takes the first `src="…"` starting with `https://private-user-images.githubusercontent.com/`, with `&amp;` read as `&`; none → `HttpError::Decode("no signed image link")`. Then one GET of that signed URL with no headers. The upload link itself is never fetched, so the route is the same for classic, OAuth and fine-grained tokens. The signed URL is used at once, well inside its 5-minute life.
   - Both: the image GET sets `limit: Some(image::MAX_BYTES)` (20 MiB, as Slack's), applies `http::check`, and accepts the body by `image_type` (leading bytes), returning `Image`; anything else is `HttpError::Decode("not a viewable image")`. The adapter's credential goes only to its own API (GitHub) or its own upload prefix (Linear).
3. **Storing and referencing** (daemon, `intake.rs:publish_snapshot(issue)`, which replaces the three identical `write_source(issues/<key>.md, issue.render())` calls): for each distinct link of the description and comments, asked once per write whatever its result, the file is `issues/<key>/<hex16(sha256(url))>.<ext>`. If such a file exists for any of `png|jpg|gif|webp`, its path is used without a request. Otherwise `tracker.image(url)`: `None` → skipped; `Ok(image)` → `write_source` with `image.extension()`, path recorded; `Err(e)` → one `{"event":"tracker-image-error","issue":key,"failure":failure(&e)}` for that link, and skipped. A link with no stored file is requested again on each pass that writes the snapshot; a pass adds the reference once its download succeeds. Then the snapshot is written with `issue.render(&stored)`.
   - `failure(&HttpError)` carries no URL and no response text: `Status` → `"HTTP <status>"`; `Transient` → its `why` in kebab-case (`no-connection`, `server-error`, `rate-limited`); `Decode` → `"unexpected answer"`.
4. **Rendering**: after the description, and after each comment, `render` appends a blank line and one `![image](<path>)` line per link of that body found in `stored`, in text order, each URL once per body. Bodies with no stored link render exactly as today.
5. **Removing** (`issues.rs:remove_snapshot(key)`): removes `issues/<key>.md` and the folder `issues/<key>/`, each ignoring NotFound. The intake drop branch, `forget_closed_sources` (which finds a key by its snapshot or its image folder) and the run's removal call it.

Added design surface:

- **Addition**: `Tracker::image`.
  - **Current evidence**: FR1; the credentials live only in the adapters (ADR-0007).
  - **Lower-surface insufficiency**: the daemon cannot authenticate without the adapter's token.
  - **Subtraction result**: no tracker image can be downloaded; FR1 unmet.
- **Addition**: GitHub `POST /markdown` before the image GET.
  - **Current evidence**: FR1 for GitHub; fine-grained tokens are a documented setup (`docs/GUIDE.md`) and cannot fetch a private upload link directly (python-github-backup README).
  - **Lower-surface insufficiency**: a direct GET of the upload link leaves fine-grained setups on private repositories with links agents cannot open. Keeping both routes (direct first, Markdown on failure) adds a branch while the Markdown route alone serves every token type.
  - **Subtraction result**: GitHub images in private repositories under a fine-grained token stay unreachable; FR1 unmet for that setup.
- **Addition**: `image_links` and the `stored` parameter of `render`.
  - **Current evidence**: FR1 places each image after the body holding it.
  - **Lower-surface insufficiency**: `render` is the only writer of the snapshot format.
  - **Subtraction result**: images would not be referenced from the snapshot agents read.
- **Addition**: `sources/issues/<key>/` folder and `remove_snapshot`.
  - **Current evidence**: FR2, AC-072/073.
  - **Lower-surface insufficiency**: images named only by hash under a shared folder (as `sources/slack/`) could not be removed per issue, and a dropped issue's images would stay readable.
  - **Subtraction result**: a dropped issue's images stay where planners read; AC-072/073 unmet.
- **Addition**: `image.rs` move and `Image::extension`.
  - **Current evidence**: the viewable-type rule, the 20 MiB ceiling and the extension mapping are facts Slack and tracker storage must agree on.
  - **Lower-surface insufficiency**: a second copy in the tracker would duplicate GH-163's rule.
  - **Subtraction result**: two definitions of the accepted image types.

### Data Contracts

```yaml
Contract: Tracker::image(url)
Input: an image-syntax URL from issue text (untrusted)
Output:
  None: url is not on this tracker's upload prefix; no request sent
  Some(Ok(Image)): image_type in {Png, Jpeg, Gif, Webp} from leading bytes
  Some(Err(HttpError)): transport, status, read-limit (over image::MAX_BYTES, 20 MiB) or not-a-viewable-image failure
Requests:
  Linear: GET url, authorization = Linear key
  GitHub: POST https://api.github.com/markdown (token, {"text": "![](<url>)", "mode": "gfm", "context": "<owner>/<repo>"})
          then GET <first private-user-images src of the HTML>, no authorization
Invariants:
  - the Linear key goes only to https://uploads.linear.app/; the GitHub token only to the GitHub API
  - no request is sent to a URL taken from issue text other than a Linear upload; redirects drop authorization
```

```yaml
Contract: event tracker-image-error (events.jsonl)
Fields: {"event": "tracker-image-error", "issue": "<key>", "failure": "HTTP <n>" | "no-connection" | "server-error" | "rate-limited" | "unexpected answer"}
Invariants:
  - one event per failed link per pass
  - never the image URL (it can carry a signature), response text, or a header
```

```yaml
Contract: snapshot sources/issues/<key>.md
Output: today's render, plus after a body with stored images: "\n" + one "![image](<absolute path>)" line per image
Invariants:
  - TrackerIssue::heading still parses the title and URL
  - no stored image → byte-identical to today's render
```

### Amended Merged Documents

`docs/design/issue-filter-design.md` (main, d89d764) describes snapshot publication with the unchanged `render()`. This design owns the snapshot format change, so step 3 amends its text on main:

- Selected Design, Publication pass table: the two rows "written with `render()` (as today)" and "written with `render()` (as without a filter)" add ", with the issue's tracker images (`tracker-issue-images-design.md`)".
- Output Comparison, Diff method: "snapshot text equals `render()` of the same `TrackerIssue` (unchanged function)" becomes "snapshot text equals `render()` of the same `TrackerIssue`; an issue with stored tracker images also gets their references, as `tracker-issue-images-design.md` (Data Contracts, snapshot) specifies". Its Transformation pipeline coverage ("unchanged output") gains the same exception.

Its filter rules, verdicts and publication moments are unchanged.

`docs/design/issue-tree-intake-design.md` (main) states, for the same flat issue list, today's snapshots, no per-issue request for intake, and an unedited `render`. Step 3 amends its text on main:

- Acceptance Criteria, Tree rule (AC-088): "The tracker adapters shall add no tracker write and no per-issue request for intake" becomes "The tree rule shall add no tracker write and no per-issue request to read the tree"; "the same candidates, snapshots and filter inputs as today" becomes "the same candidates and filter inputs as today, and snapshots in today's format (with an issue's tracker images as `tracker-issue-images-design.md` specifies)".
- Code Inspection Evidence (`TrackerIssue::render` "Snapshot text; unchanged") and Fact Disposition Table (`render` "is not edited; snapshots do not change"): add "by the tree rule; its tracker image references are `tracker-issue-images-design.md`'s".

Its tree rule, depth setting and tracker list requests are unchanged.

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---|---|---|---|---|
| External | 404, 401, timeout, body over 20 MiB, a sign-in page, Markdown HTML without a signed link | `HttpError` / `image_type` | one `tracker-image-error` per failed link per pass; retried next pass since no file exists | the link stays in the text as today; other images and the snapshot are written; the reference appears on the pass the download succeeds |
| Infrastructure | write to `sources/` fails | `write_source` error | propagated as other snapshot write failures | as for any snapshot write failure |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice on `origin/main`. **Selection Reason**: one value unit (an image in a GitHub issue reaches the snapshot) proves every layer; Linear adds only its adapter method.

### Technical Dependencies and Implementation Order

1. **Reset the branch to main** — remove the previous GH-162 implementation (Migration Strategy). Prerequisite for everything else.
2. **`image.rs` move + `Image::extension`, `stored_image` uses it** — shared rule both trackers need.
3. **`image_links`, `render(&stored)`, GitHub `Tracker::image` (Markdown render + signed GET), `publish_snapshot`, `remove_snapshot`, `RecordingTracker` images, and the `issue-filter-design.md` and `issue-tree-intake-design.md` amendments (Amended Merged Documents)** — first vertical slice (AC1, AC1a, AC3–AC7, the run-ending removal proof).
4. **Linear `Tracker::image`** and its daemon test over the real adapter (AC2).

### Migration Strategy

The baseline is `origin/main`, which already holds GH-163's byte bodies, read limits and redirect handling. The branch `ovenspring/GH-162` carries an earlier implementation (SVG/BMP/TIFF conversion, snapshot index, worker thread, Markdown-API re-signing, staged-write failure handling) that this design does not keep. The first task merges `origin/main`, restores main's version of every path in `git diff --name-only origin/main...HEAD` other than this document (`docs/design/issue-filter-design.md` and `docs/design/issue-tree-intake-design.md` included, so step 3 amends main's text), deletes files that exist only on the branch (`crates/daemon/src/images.rs` among them), and commits, citing the owner's PR #170 review `review-6250708990`. No state migration: existing snapshots are rewritten on the next pass.

## Security Considerations

- **Authentication & Authorization**: the Linear key is sent only to URLs on its upload prefix; the GitHub token only to the GitHub API (`POST /markdown`), and the signed image GET carries none. The transport never forwards authorization across redirects. Agents gain no credential.
- **Input Validation**: URLs come from issue text; they select only whether a request is sent (prefix check), what the Markdown API is asked to render, and the file name (hash of the URL, never the URL's own path). The GitHub image GET goes only to a `private-user-images.githubusercontent.com` URL taken from GitHub's own answer. Bodies are accepted only by image signature and read up to 20 MiB.
- **Sensitive Data Handling**: `tracker-image-error` carries only the issue key and a fixed failure detail (Data Contracts); image URLs, which can carry a signature (GitHub `jwt`, Linear signed uploads), response text and headers are never logged.
- **Filter boundary**: images are fetched only in the branches that write a snapshot, and removed in every branch that removes one (AC6).

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| HTTP transport (adapter contract tests, and the Linear daemon test) | Yes | recorded transport asserts URL, method, body, authorization header and limit (`Some(image::MAX_BYTES)` on each image GET) |
| Tracker (GitHub-shaped daemon integration tests) | Yes | `RecordingTracker` serves image bytes per URL and counts requests |
| File system | No | assertions read `sources/` |

### Integration Verification Points

- `crates/cli/tests/intake_int.rs`: AC1, AC3 (files present → no image request and an identical snapshot; then a description edit and an added label with the same links → still no image request, and the snapshot holds the edited text and the label with the same references), AC5 (two failing links → two events without URL; next pass succeeds → reference added), AC6 (drop and close), AC7 through the daemon with `RecordingTracker`.
- `crates/cli/tests/intake_int.rs`, AC2 end to end: the daemon connected to the real `Linear::with_api` adapter (`ConnectedTracker { kind: Linear, client }`) over a recorded transport that answers the open-issues query with a description holding `![x](https://uploads.linear.app/…)` and that URL with JPEG bytes. Asserts the image GET's `authorization`, the `.jpg` file under `sources/issues/<key>/` equal to the bytes, and the snapshot's `![image](<path>)` line after the description.
- `crates/cli/tests/issue_record_lifetime_int.rs`, run-ending removal (AC6): on the `dropped_with_its_release_held` fixture, write `sources/issues/<KEY>/<name>.png` beside the snapshot once it exists and before `begin`; when the run reaches `Dropped` and the working record still has `release_due = true`, assert both `sources/issues/<KEY>.md` and `sources/issues/<KEY>/` are gone. This observes removal at the ending save, before release, as `docs/design/issue-record-lifetime-design.md` (Acceptance Criteria, Selected Design §1) requires; a release-time cleanup would fail it.
- `crates/integrations/tests/tracker_contract.rs`: GitHub `image` sends exactly `POST /markdown` (body `text`, `mode: gfm`, `context`) then a GET to the returned signed `src` with no authorization and `limit: Some(image::MAX_BYTES)`, and HTML without a signed `src` gives an error and no GET (AC1a); Linear `image` request shape, its limit included; a link off the upload prefix sends no request (AC4).
- Unit tests in `tracker/mod.rs` for `image_links` (Markdown, `<img src>`, bare and `[name](url)` links ignored) and `render` with a stored map.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: for a tracker issue with uploaded images, the snapshot names local files whose bytes equal the tracker's, and an issue without them renders as today.
- **Verification method**: integration tests above with fixture `crates/cli/tests/fixtures/images/kiwi.png`; byte comparison of stored files; string equality of snapshots against literal expectations.
- **Verification timing**: after the first vertical slice.

### Early Verification Point

- **First verification target**: AC1 through `RecordingTracker` and the daemon intake pass, and AC1a at the GitHub adapter. The riskiest premise, that the Markdown route returns a signed link for a private upload in a description and a comment, was observed on `shinpr/sandbox#96` before this design (Assumed Behaviors).
- **Success criteria**: the stored file equals the fixture and the snapshot holds its `![image](<path>)` line after the right body; the adapter sends the render, then an unauthenticated GET to the signed link.
- **Failure response**: revisit the Selected Design before adding Linear.

### Output Comparison

- **Comparison input**: existing `intake_int.rs` snapshot cases (issues without images).
- **Expected output fields**: whole snapshot text.
- **Diff method**: existing equality assertions, unchanged except `render(&BTreeMap::new())` (AC7).

## Design Boundaries

- **Intentional limitations** (owner: ordinary case only, `review-6250708990`): images on other hosts, image types other than PNG/JPEG/GIF/WebP, images over 20 MiB, non-image attachments, and GitHub Enterprise hosts are not downloaded and stay as links. Images in an issue are frozen with its snapshot once a run selects it, as its text is. A persistently failing image is retried and logged on each pass while the issue is open.
- **Existing extension points used**: `Tracker` trait (GitHub, Linear, `RecordingTracker`); `Daemon::write_source`.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| Linear editor pastes use a form other than the verified one (Assumed Behaviors) | Medium | Low | that image stays a link as today; seen by the owner and handled as a new issue |
| The Markdown route behaves for a fine-grained token other than python-github-backup documents (observed here only with the OAuth token) | Medium | Low | the image stays a link and each pass logs `tracker-image-error` (`unexpected answer`); only `GitHubApi`'s `image` would change |

## References

- `sources/answers/GH-162-spec-141.md`, `sources/answers/GH-162-spec-143.md`
- `docs/design/slack-reply-images-design.md`
- python-github-backup README, "About Attachments": https://github.com/josegonzalez/python-github-backup
