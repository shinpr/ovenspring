# Images in a tracker issue reach the agents Design Document

## Overview

People put images in GitHub Issues and Linear issues, in the description and in comments. Today the snapshot agents read keeps only the tracker's links. An agent cannot open them without a signed-in tracker account, so the owner is asked to share the images another way. With this design the daemon downloads each image the tracker hosts, using the tracker's own access, into a per-issue folder under `sources/issue-images/`, outside the `sources/issues/` folder the planner reads. An image in a format the agent CLIs do not show (SVG, BMP, TIFF) also gets a PNG copy. The daemon writes an index in that folder. The index lists each image link with the local file to open, or says it is not downloaded yet. Each index is named after the snapshot text it belongs to. The snapshot is the requester's text exactly as today, followed by one line that points to its own index. A snapshot is one file written in one rename, so whatever snapshot an agent or the lead reads names the index written for that text. The daemon trusts an index only when the current snapshot ends with the line naming it, checked by hash, never by reading the requester's text, and only that index counts as stored images. Snapshots are published exactly when they are today. Downloads and conversions run on a worker thread, off the daemon's loop. The loop starts them, and when they finish it writes the files and fills in the index entries of the snapshot that is current then. A not-downloaded image is tried again after each tracker read. For GitHub, a retry asks GitHub's Markdown API to render the stored link, which gives a fresh signed link whether or not the issue still shows the image. The images are removed with the snapshot on a drop or a close, and at the release after a run ends.

## Background and Context

### Prerequisite Documents

- `docs/prd/issue-intake-filter-prd.md`: AC-072 (a dropped issue's snapshot is removed so no agent reads it; the filter receives the issue's text), AC-073 (an unchanged issue does not run the filter again), AC-074 (once proposed, the work uses the content the lead selected, and later tracker edits do not change it), AC-081 (work on a selected issue goes on when the issue is later held or excluded). The images follow each of these.
- `docs/prd/oven-spring-product-wide-prd.md`: the tracker is Linear or GitHub Issues (AC-012). Agents work from the requester's words.
- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: state, including `sources/`, lives in the factory's state directory outside the repository. The images are state files there.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: the daemon alone talks to the tracker and holds its credentials. The image download runs in the daemon process. Agents get local files, not credentials.
- `docs/design/factory-core-design.md` (the daemon acts on a changed item within 5 seconds; the loop reads the board, channel events and timers each pass) and `docs/design/issue-cleanup-design.md` (slow work runs off the loop; the release moves folders aside with `discard` and reports a failure as `cleanup-error`). Image requests and conversions follow the same rule.
- `docs/design/issue-filter-design.md` § Selected Design, Publication pass: when intake publishes and removes snapshots, including the `Proposing` guard on publication, drops and cleanup. This design keeps every one of those rules and changes only the snapshot's content (Data Contracts, Snapshot and index).
- `docs/design/issue-record-lifetime-design.md`: Selected Design §1 removes the run's snapshot before the ending save, and a failed apply is filed again. §2 returns a released key to intake from the tracker's current content. Its invariant: from the ending save until intake publishes new content, the planner finds no input of that run under `sources/issues/`. Image files never live under `sources/issues/`, so that invariant holds for them too.

### External Resources Used

| Resource (project-tier label) | Feature-specific identifier | Notes |
|---|---|---|
| GitHub REST API | `GET /repos/{owner}/{repo}/issues?state=open` and `GET /repos/{owner}/{repo}/issues/{n}/comments` with `Accept: application/vnd.github.full+json` (adds `body_html` beside `body`) | Media type documented at https://docs.github.com/en/rest/issues/issues |
| GitHub Markdown API | `POST /markdown` with `{"text": "![](<link>)", "mode": "gfm", "context": "<owner>/<repo>"}` | Renders a stored upload link into HTML whose `<img src>` is a signed URL. Used only by a retry (https://docs.github.com/en/rest/markdown/markdown) |
| GitHub image storage, signed | `https://private-user-images.githubusercontent.com/<user>/<n>-<uuid>.<ext>?jwt=...` in `body_html` | Signed for about 5 minutes (observed `exp - nbf = 300`). Answers 200 directly. Fetched with no authorization header |
| GitHub image storage, legacy | `https://user-images.githubusercontent.com/<user>/<n>-<uuid>.<ext>` in both `body` and `body_html` | Unsigned. Answers 200 directly without credentials (observed on `osm-americana/openstreetmap-americana#491`). Fetched with no authorization header |
| GitHub upload link | `https://github.com/user-attachments/assets/<uuid>` in `body` | Used only as the image's identifier (the index's link). Never fetched |
| Linear file storage | `https://uploads.linear.app/...` in `description` and comment `body` | "You can pass the same access token and `authorization` header as you would when making requests to our GraphQL API" (https://linear.app/developers/file-storage-authentication) |

No project-tier `docs/project-context/external-resources.md` exists. The rows above are the only external identifiers this feature uses.

### Requirement Convergence

- **Outcome**: When someone puts images in an issue on Linear or GitHub Issues, the agents working on it can open them, so the owner is not asked to share them again in another way.
- **Non-Goals**: None stated.
- **Left open by the owner**: None.

The factory settled the scope this way. "Images put in an issue" means images the tracker hosts that were uploaded into the description or a comment, in any image format the tracker accepts. An image that is only linked from another site stays as written. The daemon sends tracker credentials only to the tracker's own hosts.

### Standards and Assumptions

#### Applicable Standards
- [x] Tracker HTTP goes through `ovenspring_integrations::http::Transport`, with `check` classifying statuses `[implicit]` - Evidence: `crates/integrations/src/http.rs`, `crates/integrations/src/github.rs:request/call`, `crates/integrations/src/tracker/linear.rs:query` - Confirmed: Yes
- [x] State files are placed through `Store::source` under `<state>/sources/` `[implicit]` - Evidence: `crates/store/src/lib.rs:281-283`, `crates/daemon/src/issues.rs:write_source` - Confirmed: Yes
- [x] Work that can block for longer than a pass runs on its own thread, and the loop takes its result on a later pass: the filter command (`FilterRun.handle`, taken by `take_filter_run`) and folder deletion (`delete_off_the_loop`, taken by `take_removals`) `[implicit]` - Evidence: `crates/daemon/src/intake.rs:start_next_filter_run, take_filter_run`, `crates/daemon/src/lib.rs:517-550, 653, 692` - Confirmed: Yes
- [x] A folder the factory no longer uses leaves its path in one rename into `Store::removing()` and is deleted off the loop (`Daemon::discard`). A failed deletion becomes `cleanup-error`, and what a stopped run left there is deleted at the next start `[implicit]` - Evidence: `crates/daemon/src/issues.rs:2049-2075`, `crates/daemon/src/lib.rs:517-550`; the release discards `apps/<key>` this way (`crates/daemon/src/issues.rs:1832-1835`) - Confirmed: Yes
- [x] Adapters are proven against recorded responses, and daemon behavior through CLI integration tests with `RecordingTracker` `[implicit]` - Evidence: `crates/integrations/tests/tracker_contract.rs`, `crates/integrations/tests/common/mod.rs:Recorded`, `crates/cli/tests/support/recording.rs:RecordingTracker`, `crates/cli/tests/intake_int.rs`, `crates/cli/tests/issue_cleanup_int.rs` - Confirmed: Yes
- [x] Dependencies pass `cargo deny` (`multiple-versions = "deny"`, a license allow-list, `skip` entries with a reason), run through `.github/scripts/check-dependencies.py`. A new crate version must be at least 7 days old `[explicit]` - Source: `deny.toml`, `.cargo/config.toml`, `.github/scripts/check-dependencies.py` - Confirmed: Yes

#### Assumed Behaviors
- [x] GitHub's `body_html` (full+json) carries each attached image as `<img src="https://private-user-images.githubusercontent.com/...-<uuid>.<ext>?jwt=...">`. That URL returns the image with no authorization header, for public and private repositories, in descriptions and comments. The raw `body` keeps `https://github.com/user-attachments/assets/<uuid>`, or the older `https://user-images.githubusercontent.com/<user>/<n>-<uuid>.<ext>`, with the same uuid - Evidence: public `shinpr/claude-code-workflows#114` (read-only). Private `shinpr/sandbox#96`, which the owner prepared for this check. The owner's answer: "body_html carries a signed private-user-images.githubusercontent.com link that returns 200 image/png without a token" (`sources/answers/GH-162-spec-141.md`). The factory observed the description's `bf7a8d03-...` and the comment's `20e1b8a7-...` images in both `body` and `body_html`. Each signed URL returned `200 image/png` with 0 redirects and no token. Images uploaded before GitHub's 2023 change keep the legacy form instead. On public `osm-americana/openstreetmap-americana#491` (read-only, 2026-12-08), `body_html`'s `<img src>` and the raw `body` both hold the same unsigned `https://user-images.githubusercontent.com/1732117/178804202-7f4c7f75-...svg`. It returned `200 image/svg+xml` with 0 redirects and no token - Design effect: every GitHub download, first and retry. The signed URL is fetched with no credential, so the kind of token the owner connected (classic, OAuth or fine-grained, `docs/GUIDE.md` § GitHub) matters only for reading the issue, which intake already does, and for a retry's render (next entry) - Confirmed: Yes
- [x] GitHub's Markdown API turns a stored upload link into a signed URL, given the repository as `context`, whether or not any issue still shows the image. With a fine-grained token, this needs read access to the repository's contents - Evidence: observed on 2026-12-08 (review finding I007). The factory took the `user-attachments/assets/<uuid>` link from private `shinpr/sandbox#96`'s raw body and sent `POST /markdown` with `text="![img](<link>)"`, `mode=gfm`, `context=shinpr/sandbox`, using the owner's signed-in `gh` token (OAuth, `gho_`). The HTML's `private-user-images.githubusercontent.com` src returned `200 image/png` with no credential, and the bytes decoded as a 171×88 PNG. The request names only the link, not the issue, so the issue's current content does not matter. For fine-grained tokens: python-github-backup uses this route because "fine-grained personal access tokens (`github_pat_...`) ... cannot download attachments from private repositories directly". Its README says "The token needs read access to contents for this", and that without that access "the Markdown API still responds but does not sign the image URLs" (https://github.com/josegonzalez/python-github-backup, README "attachments"; `github_backup.py:get_jwt_signed_url_via_markdown_api`). Oven Spring's fine-grained setup already requires **Contents** read and write (`docs/GUIDE.md:51`) - Design effect: the GitHub retry route. The factory has not observed it with a fine-grained token itself. Unsigned HTML is a failed attempt: the image stays not downloaded, and the agent sees that (Risks) - Confirmed: Yes (classic/OAuth observed; fine-grained from a third-party source)
- [x] Linear's file storage serves an uploaded image to the GraphQL API's own `authorization` header and refuses it without one. The image appears as markdown image syntax `![...](https://uploads.linear.app/...)` in the `description` and comment `body` - Evidence: https://linear.app/developers/file-storage-authentication. The owner's answer for NOR-39: "an image in its description and one in a comment, uploaded through the API's fileUpload ... Both return 401 without the key and 200 image/png with the key in the authorization header". `crates/integrations/src/tracker/linear.rs:query` builds that header. The editor's native form has independent evidence. T3 Code's reproduction of a pasted image reports GraphQL-returned URLs and successful authorized GETs for an image in a description and one in a comment (https://github.com/pingdotgg/t3code/issues/39085). Its fix uses the markdown image shape in description and comment fixtures (https://github.com/sachssem/t3code/commit/be92c9225eec4c13add0aa10be9340ed2533a58a). Orca documents the same fields and host for pasted images (https://github.com/stablyai/orca/blob/main/skill-guides/linear-tickets.md#inline-media). The owner declined to make an editor sample ("Proceed. Don't ask me for work on a guess.", `sources/answers/GH-162-spec-143.md`) - Design effect: the Linear route - Confirmed: Yes. The exact markdown the owner's editor writes is a residual risk confined to the Linear adapter's detection (Risks)
- [x] Every supported agent CLI shows a local PNG, JPEG, GIF or WebP file to the model when the agent opens its path, and none shows SVG as a picture - Evidence: Claude Code `Read` ("PNG, JPEG, GIF, and WebP files are returned as visual content", https://code.claude.com/docs/en/tools-reference). OpenCode `read` ("passes PNG, JPEG, GIF, WebP, and PDF files to the model, up to 20 MiB", https://opencode.ai/docs/tools/); "SVG ... treated as text" (https://opencode.ai/docs/attachments#formats). Codex 0.174.0 `codex features list` shows `view_image stable true`, and `crates/agents/src/backend.rs:codex_isolation` turns off only `image_generation` among image features. agy 1.5.22 `agy changelog`: "images the agent views ... are now scaled down", "large WebP images opened by the agent" - Design effect: no launch change. A tracker image in another format gets a PNG copy (Selected Design) - Confirmed: Yes
- [x] The image formats the trackers accept: GitHub lists "PNG (`.png`)", "GIF (`.gif`)", "JPEG (`.jpg`, `.jpeg`)", "SVG (`.svg`)" as "supported in all contexts", and also "Bitmap and TIFF images (`.bmp`, `.tif`, `.tiff`)". The limit is "10MB for images and gifs" (https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/attaching-files). Linear's documentation names no image formats and no size limit (https://linear.app/docs/editor, https://linear.app/developers/how-to-upload-a-file-to-linear) - Design effect: the conversion set is SVG, BMP and TIFF. Other formats are stored as served (Design Boundaries) - Confirmed: Yes
- [x] `resvg` 0.50.0 (published 2026-11-11, older than the 7-day publish age) renders SVG to PNG in pure Rust (`tiny-skia`, no system libraries). Text is drawn when its `text` feature is on and fonts are loaded. A raster image inside the SVG (`<image href="data:image/png;base64,...">`) is drawn only with the `raster-images` feature (resvg v0.50.0 `crates/resvg/src/image.rs`: without it `render_inner` skips every non-SVG `ImageKind`). Which hrefs reach a decoder is set by `usvg::Options::image_href_resolver`: `resolve_data` handles `data:` URLs, and the default `resolve_string` reads local files (usvg v0.50.0 `crates/usvg/src/parser/image.rs:29-86`). `image` 0.25.10 decodes BMP and TIFF and encodes PNG - Evidence: a disposable probe in a temporary copy of the workspace (review finding I003, 2026-12-08). The probe added `resvg = { version = "=0.50.0", default-features = false, features = ["text", "system-fonts", "raster-images"] }` and `image = { version = "0.25.10", default-features = false, features = ["bmp", "tiff", "png"] }` to `crates/daemon`, with `resolve_string` returning `None` and system fonts loaded. It rendered a 100×100 SVG with three elements: a red PNG embedded as `data:image/png;base64` at (0,0,40,40), an `<image href>` naming an existing blue PNG file by absolute path at (50,50,40,40), and the text "Hi". Pixel (20,20) was `(255,0,0)`, the embedded picture. Pixel (70,70) was `(255,255,255)`, so the file was not read. The text box had 86 dark pixels. The written PNG decoded through `image` as 100×100 - Design effect: the conversion dependencies, their features and the data-only resolver - Confirmed: Yes
- [x] The two crates pass the dependency gate with the `deny.toml` change below, and fail it without that change - Evidence: in the same temporary copy, `cargo deny check` (0.21.0) reported, beyond the baseline's three serde_json advisories (whose patched releases are in quarantine, and which `check-dependencies.py` already handles): license rejections of `arrayref` 0.3.9 (BSD-2-Clause, through `tiny-skia`, resvg's core renderer), `foldhash` 0.2.0 and `slotmap` 1.1.1 (Zlib, through `read-fonts` and `fontdb`), and duplicates `miniz_oxide` 0.8.9 beside 0.9.1 and `roxmltree` 0.20.0 beside 0.21.2. `png` 0.18.1, the newest release, depends on `miniz_oxide` 0.8, while `flate2` (through ureq) uses 0.9. `fontconfig-parser` 0.5.8 depends on `roxmltree` 0.20 (Linux font loading), while `usvg` uses 0.21; its 0.5.9 is within the publish-age quarantine. With the diff in Main Components › Dependency policy, `cargo deny check bans licenses sources` reported `bans ok, licenses ok, sources ok`, and `python3 -I .github/scripts/check-dependencies.py` exited 0 - Design effect: `deny.toml` is a changed file. Any `resvg` feature set keeps `tiny-skia`, so dropping features cannot avoid the BSD-2-Clause entry - Confirmed: Yes
- [x] Launched agents can read files under `<state>/sources/` - Evidence: `crates/agents/src/backend.rs:claude_args` (`--add-dir` the state directory), `agy_args`, Codex sandbox reads unrestricted. Every step already reads `sources/issues/<key>.md` through its `refs` (`crates/daemon/src/issues.rs:file_step`) - Confirmed: Yes
- [x] The sprint-plan step's inputs under `sources/` are the `sources/issues` folder and the sprint's own answers and recovery logs, named one by one; no step names `sources/` as a whole - Evidence: `crates/daemon/src/sprint.rs:file_sprint_step` (refs: `source("issues")`, `sources("answers", "md")`, `sources("recoveries", "log")`), `factory/steps/sprint-plan.md:12` ("every open issue under `sources/issues/`") - Design effect: a folder beside `sources/issues/` is outside the planner's input enumeration; the planner reaches an image only through the pointer line of a snapshot it reads - Confirmed: Yes
- [x] ureq 3.5.2, the production transport, follows up to 10 redirects and by default sends no authorization header on any redirect (`RedirectAuthHeaders::Never`) - Evidence: `~/.cargo/registry/src/*/ureq-3.5.2/src/config.rs:1077`; `crates/integrations/src/http.rs:Ureq::new` sets neither - Design effect: Linear's key never follows a redirect off `uploads.linear.app` (Security Considerations) - Confirmed: Yes
- [x] `Tracker` is `Send + Sync`, and the daemon holds it as `Arc<dyn Tracker>` - Evidence: `crates/integrations/src/tracker/mod.rs:111`, `self.services.tracker.client` - Design effect: the image worker thread calls `Tracker::image` on a clone of that `Arc` - Confirmed: Yes

#### Quality Assurance Mechanisms
- [ ] Rust offline quality gate — Enforces: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`, `cargo test --workspace`, `cargo build --release`, dependency checks (`.github/scripts/check-dependencies.py`, `cargo machete`) — Config: `.github/workflows/ci.yml`, `deny.toml` — Covers: project-wide — Status: `adopted`. This design adds `resvg` and `image` with the features above to `crates/daemon`, and changes `deny.toml` as Main Components › Dependency policy states. `sha2` is already a daemon dependency.
- [ ] Tracker contract tests — Enforces: adapter requests, headers and decoding against recorded responses — Config: `crates/integrations/tests/tracker_contract.rs` — Covers: `crates/integrations/src/tracker/*` — Status: `adopted`
- [ ] Intake, sprint and cleanup integration tests — Enforces: snapshot publication, retry, removal and responsiveness — Config: `crates/cli/tests/intake_int.rs`, `crates/cli/tests/issue_cleanup_int.rs` — Covers: `crates/daemon/src/intake.rs`, `crates/daemon/src/issues.rs` — Status: `adopted`

### Problem to Solve

An agent reads an issue only through `sources/issues/<key>.md`. That file carries the tracker's image links, and those links need a signed-in tracker account. The agent cannot see the image, so the owner is asked to share it again.

### Current Challenges

- Nothing in the repository fetches content an issue links to.
- `http::Response.body` is a `String` read with `read_to_string` under ureq's 10 MB default limit (`crates/integrations/src/http.rs`). Image bytes are not UTF-8, and the read error is reported as `Transient NoConnection`.
- GitHub reads use `application/vnd.github+json`, so only the raw markdown arrives.
- `write_source` writes the snapshot in place with `fs::write` (`crates/daemon/src/issues.rs:2171`). A failure partway through leaves a truncated snapshot.
- A selected issue's snapshot is never written again (`intake.rs:397`), and held and tree-excluded issues leave the intake list (`crates/daemon/src/intake.rs:327-346`).
- Every HTTP call blocks the thread that makes it for up to its timeout (`crates/integrations/src/http.rs:121-124`). The daemon's loop must act on a changed item within 5 seconds (`docs/design/factory-core-design.md`, Non-Functional Requirements).
- The planner reads the whole `sources/issues/` folder (`crates/daemon/src/sprint.rs:156`), so anything stored inside it is planner input.

### Requirements

#### Functional Requirements

- FR1: An image the tracker hosts, in an admitted issue's description or comments, is stored under the state directory, and the index its snapshot names gives the local file for its link. This covers GitHub Issues and Linear. A PNG, JPEG, GIF or WebP image is opened as stored. An SVG, BMP or TIFF image also gets a PNG copy, and the index names that copy. The snapshot is the requester's text as today, followed by one line pointing to the index.
- FR2: The images follow the snapshot. They are downloaded only for a link listed as not downloaded in the index a current snapshot names, so only for issues intake has published. They are removed when the snapshot is removed on a filter drop (AC-072) or a close outside a run, and at the release after a run ends. Once the issue is selected (AC-074), its snapshot is never written again. Only its index changes, when a not-downloaded image is stored.
- FR2a: A not-downloaded image is tried again after each successful tracker read, with the tracker's access, whether or not the issue is still in the intake list (AC-081) and whether or not the issue still shows the image.
- FR2b: Only the index that the key's current snapshot names counts as stored images. A folder that outlived its snapshot, or an index written for text that never became the snapshot, never reaches a snapshot or a retry.
- FR3: The filter's input and its change hash stay the tracker's original text (AC-072, AC-073).
- FR4: Publication, removal and the open list follow `docs/design/issue-filter-design.md` § Publication pass unchanged: when a snapshot is written, when it is removed, the `Proposing` guard, `tracker-issues` and `IssueOpened`.

#### Non-Functional Requirements

- **Daemon responsiveness**: the existing contract stands: the daemon acts on a changed item within 5 seconds (`docs/design/factory-core-design.md`). No image request, Markdown render or conversion runs on the loop. The loop adds only steps whose time does not grow with a request: it starts the worker, and when the worker has finished, it writes the bytes it returned, rewrites index lines and prunes the files of one issue - Source: factory-core and issue-cleanup designs.
- **Image freshness**: a newly listed image is requested as soon as no image work is running; a not-downloaded image is requested again after each successful tracker read (every 60 s) - Source: selected in Design Convergence as the lowest level that delivers FR1 and FR2a.
- **Image size**: the factory sets no download size limit of its own. A response body is read whole, and every `image/*` response is stored. The PNG copy of an SVG is drawn at most 2048 pixels on its longer side - Source: the issue records no exclusion. GitHub limits images to 10 MB itself. The 2048 bound keeps a hostile SVG's declared size from setting the daemon's memory use, and it is above the size Claude Code and agy scale images down to.

## Acceptance Criteria (AC) - EARS Format

### Images reach the agents

- [ ] **When** intake writes the snapshot of an issue whose description and one comment each hold an image the tracker hosts, the system shall write `sources/issue-images/<key>/index-<h16>.md`, where `<h16>` is the first 16 hex characters of `sha256(render())`, listing each image link, and the snapshot shall be the issue's `render()` text byte for byte, followed by the pointer line naming that index's absolute path. After the image work that follows, each image shall be stored as a file under `sources/issue-images/<key>/` whose content equals the downloaded bytes, and the index line of its link shall name the file's absolute path. GitHub images come through `body_html`'s signed URL. Linear images come through the API's authorization header.
- [ ] **When** an issue has no image the tracker hosts, the system shall write its snapshot as `render()` alone, with no pointer line, as today, so it binds no index. No folder is created for it, and an existing folder is moved aside after the write (see Images follow the snapshot).
- [ ] **When** the tracker serves a PNG, JPEG, GIF or WebP image, the stored file shall carry the matching extension (`.png`, `.jpg`, `.gif`, `.webp`).
- [ ] **When** the tracker serves an SVG, BMP or TIFF image, the system shall store it as served and also store a PNG drawn from it, and the index shall name the PNG. For an SVG with text, the PNG shall show the text. For an SVG whose visible content is a PNG embedded as a `data:` URL, the PNG shall show that picture. An `href` to a file or URL inside the SVG shall be neither read nor drawn.
- [ ] **If** an image cannot be downloaded (an HTTP error or failure, a response that is not `image/*`, or a failed conversion), **then** its index line shall stay not downloaded, and the snapshot is unaffected.
- [ ] **If** the index a current snapshot names lists an image as not downloaded, **then** after each successful tracker read the system shall request it again. On success it shall store the image and change only that entry of the index, and a selected snapshot shall stay byte for byte. This holds while the issue is held or excluded (AC-081), and after the requester has removed the image from the issue. For GitHub, the request renders the link through the Markdown API with the repository as context and uses the signed URL in the result.
- [ ] **If** a snapshot does not end with the pointer line whose `<h16>` is the hash of the text before it, or the index that line names is absent (every snapshot written before this change), **then** the system shall make no image request for it and, when it is selected, leave it byte for byte, whatever its text holds.
- [ ] **If** writing an unselected snapshot fails after the new index was written, and the lead then selects the issue, **then** every image request for the issue shall act only on links of the index the selected snapshot names, and the selected snapshot and that index shall still name each other.
- [ ] **When** image work finishes for a link whose line in the index the key's current snapshot names is no longer not downloaded, or for a key whose current snapshot names no index listing it, the system shall write no file for that result.

### Images follow the snapshot

- [ ] (ubiquitous) No image file and no index is stored under `sources/issues/`; that folder holds only snapshots, as today.
- [ ] **When** the filter drops an issue or the issue closes outside a run, on a pass where intake removes the snapshot (outside `Proposing`), the system shall remove its image folder together with its snapshot, including a folder left without a snapshot.
- [ ] **When** a run's ending save succeeds, the system shall have removed the snapshot, and the release that follows shall move the image folder aside and delete it. A failure there is reported as `cleanup-error`. **While** that release is due, or after its move failed, the inputs of a sprint-plan item shall contain no file of that run (no snapshot under `sources/issues/`, and no image or index of the run reachable from a snapshot there).
- [ ] **If** the ending save fails, **then** the image folder shall stay in place: only the release removes it after a run.
- [ ] **If** the release could not move the image folder aside, and the same key is later admitted again, **then** the system shall count no file of that folder as stored. It shall download every image of the new content again, and no index of a later snapshot shall name a file the old folder held.
- [ ] **When** the system writes an unselected snapshot without images and `sources/issue-images/<key>/` exists, it shall write the snapshot first and move the folder aside only after that write succeeds. **If** the snapshot write fails, **then** the previous snapshot, the index it names and every file the folder held shall stay. **If** moving the folder aside fails after the write, **then** the new snapshot stays published, no file of the folder counts as stored, and the next pass that writes the key's snapshot moves it aside again or prunes it.
- [ ] **While** an issue is selected (AC-074), the system shall not write its snapshot and shall remove none of its images.
- [ ] **While** the sprint is in `Proposing`, intake shall write, remove and prune no snapshot and no image folder, a drop verdict included; the drop and its folder removal are applied on the first pass after `Proposing` ends.
- [ ] **If** writing the snapshot fails, **then** the previous snapshot shall stay on disk byte for byte, and the index it names and every file the folder held before the pass shall still be there. The next successful write shall leave the folder holding only the index the new snapshot names and the files that index names.
- [ ] **If** the filter has not admitted an issue (it is dropped, or still waiting without a provisional snapshot), **then** the system shall download none of its images.
- [ ] (ubiquitous) The filter's input JSON and its hash are computed from the tracker's original text, so a changing signed URL never runs the filter again (AC-073).
- [ ] (ubiquitous) A snapshot is published on the pass the issue-filter design publishes it, with or without images; `tracker-issues` and `IssueOpened` are unchanged.

### The daemon loop stays responsive

- [ ] **While** an image request is pending, the daemon shall go on passing: a board item changed during the request is acted on within the existing 5-second bound, and the owner's messages are taken in.

### Credentials stay with the tracker

- [ ] **When** an image request is redirected, the transport shall send the redirected request without the authorization header.

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/integrations/src/http.rs` | `Response.body` becomes bytes, read without a size limit; redirects never carry authorization (set explicitly) |
| Existing | `crates/integrations/src/tracker/mod.rs` | `TrackerImage`, `TrackerIssue.images`, `Tracker::image` |
| Existing | `crates/integrations/src/tracker/github.rs`, `crates/integrations/src/github.rs` | full+json for the tracker reads; images from `body_html` paired with `body` links; image fetch by signed or legacy URL; retry through the Markdown API |
| Existing | `crates/integrations/src/tracker/linear.rs` | images from markdown image syntax; image fetch with the query's authorization |
| Existing | `crates/daemon/src/lib.rs` | `image_run` and `image_requests` fields; `take_image_run` in the pass beside `take_filter_run` |
| New | `crates/daemon/src/images.rs` | the worker (fetch and convert, no disk writes), index naming, rendering and reading, the binding check, file naming, storing, pruning |
| Existing | `crates/daemon/Cargo.toml`, `deny.toml`, `Cargo.lock` | `resvg` and `image` with the features above; the dependency policy change |
| Existing | `crates/daemon/src/intake.rs` | index and pointer at publication; start of image work; folder removal after an image-free write, on drop and on close |
| Existing | `crates/daemon/src/issues.rs` | `write_source` writes through a temporary file and a rename; the release discards `sources/issue-images/<key>/` |
| Existing | `crates/cli/tests/support/recording.rs`, `crates/integrations/tests/common/mod.rs` | test doubles answer image requests, and can hold one until the test releases it |
| Existing | `docs/design/issue-filter-design.md`, `docs/design/issue-tree-intake-design.md` | the snapshot contract statements this design changes (Data Contracts, Snapshot and index) |

### Integration Points
- **Integration Target**: `Daemon::intake_pass` (Admitted, Failed, provisional snapshot writes, the drop branch, all inside the existing `Proposing` guard), `forget_closed_sources`, `poll_tracker` (counts a successful read in `image_requests`), the pass (`take_image_run`), and the release (`crates/daemon/src/issues.rs` around 1832).
- **Invocation Method**: a clone of `self.services.tracker.client` (`Arc<dyn Tracker>`) moved to the worker thread, through the new `Tracker::image`; the existing `Daemon::discard`.

### Code Inspection Evidence

| File/Function | Relevance |
|---|---|
| `crates/integrations/src/tracker/mod.rs:TrackerIssue::render`, `heading` | Snapshot text and the heading prefix `sprint.rs:488` parses |
| `crates/daemon/src/intake.rs:FilterInput`, `encoded_input` | Filter input built field by field, so a new `TrackerIssue` field does not enter it |
| `crates/daemon/src/intake.rs:poll_tracker` (327-346) | Held and tree-excluded issues leave the list before intake |
| `crates/daemon/src/intake.rs:intake_pass` (389-470), `forget_closed_sources`, `selected` | Read, write, drop and close paths, all inside `if !proposing`. `intake_pass` lists as open only issues whose snapshot file exists, and raises `IssueOpened` for a newly listed one. `selected` holds for a key with a working record or proposed and not yet begun |
| `crates/daemon/src/intake.rs:start_next_filter_run`, `take_filter_run` | The pattern the image worker follows: one run at a time on its own thread, taken by the pass when finished, its result checked against the daemon's current state |
| `crates/daemon/src/issues.rs:write_source` | Writes the snapshot with `fs::write`, in place (l.2171) |
| `crates/daemon/src/issues.rs:apply` (584-596), `remove_run_snapshot`, `file_step` (878-887) | The ending save removes the snapshot and aborts on failure; a refiled step refs the snapshot |
| `crates/daemon/src/issues.rs` release (1832-1835, 1868-1873), `discard` (2049-2075) | The release moves `apps/<key>` aside with `discard`, a failure becoming `cleanup-error`, and then removes the record. `discard` can fail at the rename and leave the folder in place |
| `crates/integrations/src/tracker/github.rs:issue_comments`, `crates/integrations/src/github.rs:GitHubApi` (owner and repo) | Comments read by number; the repository the Markdown render names as `context` |
| `crates/daemon/src/overview.rs:open_issues` | Counts only `.md` entries in `sources/issues` |
| `crates/daemon/src/sprint.rs:156`, `file_sprint_step` | Planning refs name the `sources/issues` folder, which the planner reads whole |
| `crates/integrations/src/github.rs:request` | One fixed `accept` header and `authorization: Bearer <token>` for every GitHub call |
| `crates/integrations/src/tracker/linear.rs:query` | The authorization header Linear's file storage accepts |
| `crates/store/src/lib.rs:write_atomic` | The temp-then-rename pattern the snapshot, index and image writes follow |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---|---|---|---|---|
| crates/integrations/src/tracker/mod.rs:TrackerIssue::render | Snapshot text agents read | preserve | `render` is unchanged. Its output is the start of the snapshot byte for byte, and for an image-free issue the whole snapshot. The pointer line follows it, so `heading` still parses and no requester character is rewritten | crates/integrations/src/tracker/mod.rs:42-79; crates/daemon/src/sprint.rs:488 |
| crates/daemon/src/intake.rs:encoded_input | Filter input and change hash (PRD AC-072/073) | preserve | `FilterInput` is built from named fields and does not read the new `images` field. `body` and `comments` keep the tracker's original text. Signed URLs live only in `images` | crates/daemon/src/intake.rs:103-146; docs/prd/issue-intake-filter-prd.md:28-29 |
| crates/daemon/src/intake.rs:intake_pass#Dropped | Dropped issues are unreadable by agents (AC-072) | transform | The drop branch stays inside the `Proposing` guard. It removes the snapshot, then discards `sources/issue-images/<key>/` when present, on every guarded pass that sees the drop verdict, so a folder left by a failed discard goes on the next one. A worker result for the key finds no bound index and writes nothing | crates/daemon/src/intake.rs:389-428; docs/design/issue-filter-design.md Publication pass; docs/prd/issue-intake-filter-prd.md:28 |
| crates/daemon/src/intake.rs:intake_pass#publication | When an issue becomes readable and open (AC-072, AC-073) | preserve | A snapshot is written on the same passes as today, with or without images; only its content gains the pointer line, and the index is written just before it. The open list, `tracker-issues` and `IssueOpened` are unchanged | crates/daemon/src/intake.rs:410-469; docs/design/issue-filter-design.md Publication pass |
| crates/daemon/src/issues.rs:write_source | Snapshot and other source writes | transform | Stages the content in `sources/staging/`, a folder no step's refs name, on the same file system, and renames it over `<path>`; a failed rename removes the staged file. Unlike `crates/store/src/lib.rs:write_atomic`, which stages beside the target, a failure never leaves unpublished text in `sources/issues/`, which the planner reads whole. Every caller keeps its call and gets a file that is either the old or the new content; the content may be bytes, so images and indexes are written the same way | crates/daemon/src/issues.rs:write_source; crates/daemon/src/sprint.rs:file_sprint_step; crates/store/src/lib.rs:598-602 |
| crates/daemon/src/intake.rs:selected / AC-074 | Frozen content once proposed | preserve | A selected issue's snapshot is never written, as today. It names the one index written for its text, so the pair the lead selected stays together. Only that index changes: a not-downloaded entry becomes stored. Images the tracker added later are not applied, and an image removed later is still retried | crates/daemon/src/intake.rs:397, 643-647; docs/prd/issue-intake-filter-prd.md:30 |
| crates/daemon/src/intake.rs:forget_closed_sources + crates/daemon/src/issues.rs:remove_run_snapshot | Snapshot removal paths | transform | `forget_closed_sources` takes keys from `sources/issues/<key>.md` files and from `sources/issue-images/<key>/` folders, removes the snapshot, then discards the folder, under today's conditions and inside the `Proposing` guard. `remove_run_snapshot` and the ending save are unchanged. The release discards the folder like `apps/<key>`, with a failure becoming `cleanup-error`. The folder is not under `sources/issues/`, so the planner never enumerates it, and after the ending save no snapshot names it (issue-record-lifetime-design §§1–2, 8) | crates/daemon/src/intake.rs:617-640; crates/daemon/src/issues.rs:584-596, 1832-1835, 1868-1873; crates/daemon/src/sprint.rs:156 |
| crates/daemon/src/intake.rs:poll_tracker | Daemon loop blocking | transform | A successful read is counted in `image_requests`, so the pass may start the worker again for a link not downloaded that was last requested before that read, after every link not yet requested. Requests, renders and conversions run on the worker thread; the loop only starts it and takes its result | crates/integrations/src/http.rs:121-124; docs/design/factory-core-design.md Non-Functional Requirements |
| crates/integrations/src/github.rs:GitHubApi::request | GitHub API media type | transform | The issues list and the issue comments read send `application/vnd.github.full+json`. Every other GitHub call keeps `application/vnd.github+json`, the retry's `POST /markdown` included | crates/integrations/src/github.rs:319-330 |

## Design

### Change Impact Map

```yaml
Change Target: tracker issue snapshot publication
Direct Impact:
  - crates/integrations/src/http.rs (Response.body: Vec<u8>; Ureq reads bytes without a size limit; RedirectAuthHeaders::Never set explicitly)
  - crates/integrations/src/tracker/mod.rs (TrackerImage, TrackerIssue.images, Tracker::image)
  - crates/integrations/src/tracker/github.rs, crates/integrations/src/github.rs (full+json reads, images, fetch, retry through POST /markdown)
  - crates/integrations/src/tracker/linear.rs (images, fetch)
  - crates/daemon/src/images.rs (new: worker, index, binding check, naming, storing, conversion, pruning)
  - crates/daemon/src/lib.rs (image_run, image_requests; take_image_run in the pass)
  - crates/daemon/src/intake.rs (index and pointer at publication; worker start; folder removal after an image-free write, on drop and on close)
  - crates/daemon/src/issues.rs (write_source through a temporary file; release discards the image folder)
  - crates/daemon/Cargo.toml, Cargo.lock (resvg, image)
  - deny.toml (two licenses, two skip entries)
  - docs/design/issue-filter-design.md (Publication pass and Output Comparison: the snapshot is render(), followed by the pointer line when the issue has tracker-hosted images, per this design's Snapshot and index contract)
  - docs/design/issue-tree-intake-design.md (the flat-tree criterion compares snapshots under the same shared contract)
Indirect Impact:
  - Every reader of http::Response.body (JSON decoders in github.rs, linear.rs, slack.rs; http::check) decodes from bytes
  - Test transports that build Response (Recorded, SlackStub, ReleaseHost, SocketModeUnreachable) and RecordingTracker
  - GitHub issue reads carry body_html and body_text as well (larger responses)
  - Agents read one more line at the end of a snapshot with images, and the index it names
No Ripple Effect:
  - Filter input and hash, verdict persistence, AC-073 behavior
  - When snapshots are written or removed, the Proposing guard, tracker-issues and IssueOpened
  - Snapshot heading parse (sprint.rs:488), the open-issue count (overview.rs), the ending save
  - The sprint-plan item's refs (sources/issues holds only snapshots)
  - Agent launches, prompts and item requests
  - Every GitHub call other than the two tracker reads and the retry's render
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|---|---|---|---|
| `http::Response { body: String }` | `http::Response { body: Vec<u8> }` | Yes | JSON decoders use `serde_json::from_slice`. `error_message` uses `String::from_utf8_lossy`. Test transports build bodies with `.into()`. Internal crate API only |
| `TrackerIssue` | `TrackerIssue { images: Vec<TrackerImage>, .. }` | No | New field with `Default`. `FilterInput` does not read it |
| `Tracker` trait | adds `fn image(&self, image: &TrackerImage) -> Result<Response, HttpError>` | Yes | Implemented by `GitHubApi`, `Linear`, `RecordingTracker` |
| `Daemon` | adds `image_run: Option<JoinHandle<Fetched>>`, `image_requests: intake::ImageRequests` | No | Initialized empty |
| `write_source(rel, text)` writes in place | `write_source(rel, content)` stages in `sources/staging/`, then renames over the target; `content` is any bytes (`impl AsRef<[u8]>`) | No | Same calls and result |

### Data Flow

```
tracker read (each poll, on the loop as today)
  GitHub: issues + comments with full+json → body (raw), body_html (img src: signed, or legacy unsigned)
  Linear: OpenIssues query (unchanged, no public-file-urls header) → description, comment bodies
    → TrackerIssue { body, comments (original text), images: [TrackerImage{link, signed?}] }
    → FilterInput/hash from body/comments only (unchanged)
  success → image_requests counts the read; each link not downloaded last requested before it may be requested again
intake_pass (same triggers, same Proposing guard as today)
  unselected candidate to write (Admitted | Failed | provisional), not Proposing:
    no images → write render() (tmp + rename), as today;
                then, if issue-images/<key>/ exists, discard it (failure: error; the snapshot binds no index,
                so the folder's files count as nothing; the next pass discards again)
    images    → h16 = sha256(render())[:16]
                entries: for each link, the file the currently bound index names for it, else "not downloaded"
                issue-images/<key>/index-<h16>.md (tmp + rename) when its content differs;
                issues/<key>.md = render() + "\n\n" + pointer(key, h16) (tmp + rename);
                prune: delete every file in issue-images/<key>/ the new bound index does not name
                (other index-*.md included), and *.part
  Dropped, not Proposing → remove issues/<key>.md (NotFound counts as removed), then discard issue-images/<key>/
  open list, tracker-issues, IssueOpened: unchanged
  cleanup (forget_closed_sources), not Proposing: keys from issues/*.md and issue-images/*/ → remove .md, discard folder
start_image_run (each pass, after intake_pass, when no image_run is running)
  pending = for every issues/<key>.md with a bound index, in key order: its "not downloaded" links
  next = the first pending link never requested; else the pending link whose last request came before the
         latest successful read and longest ago; else nothing
  if next: record the read count at its request in image_requests; TrackerImage{link, signed: from the key's current tracker read, if listed}
        spawn worker(Arc<dyn Tracker>, key, image) → Fetched{key, link, Ok{ext, bytes, png?} | Err}
worker (own thread, no disk writes)
  tracker.image(image) → 2xx, content-type image/* → bytes; SVG/BMP/TIFF → also PNG bytes
            (GitHub, link without signed: POST /markdown renders the link → signed src → GET; unsigned HTML → error)
            otherwise → Err
take_image_run (each pass, beside take_filter_run, when the worker has finished), then start_image_run
  Ok result: if bound_index(key) lists link as "not downloaded":
       write <hex16>.<ext> (and <hex16>.png) through write_source; rewrite that index line (write_source)
     else: discard the bytes
  Err result: nothing (the line stays "not downloaded"; tried again after the next successful read)
bound index of <key>.md (a hash check, never a parse of requester text):
  let n = length of "\n\n" + pointer(key, <16 hex>) (fixed for a key); bytes = issues/<key>.md
  bound when bytes end with "\n\n" + pointer(key, h) where h = sha256(bytes[..len-n])[:16], and issue-images/<key>/index-<h>.md exists
run end
  → ending save removes issues/<key>.md, then writes the record, as today (the folder is untouched and no snapshot names it)
  → release discards issue-images/<key>/ beside apps/<key> (failure → cleanup-error); a leftover is outside sources/issues/,
    is never bound to a later snapshot, and the key's next snapshot write prunes it or moves it aside
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|---|---|---|---|---|---|
| Snapshot write | `intake_pass` Admitted/Failed/provisional branches | `write_source(render())` | `publish_snapshot(issue)`: index, pointer, prune; image-free as today plus the folder move | direct call | `intake_int.rs`: index and snapshot text |
| Image work start | each pass, after `intake_pass` | none | `start_image_run` | direct call | `intake_int.rs`: call counts, verdict pass, retry after a read |
| Image work result | each pass, beside `take_filter_run` | none | `take_image_run` writes files and index lines for the current bound index | direct call | `intake_int.rs`: files, index lines, stale results discarded |
| Bound index | every decision on stored images, every request and every result | none | `bound_index(key)`: the hash check on `<key>.md`'s ending | direct call | `images.rs` unit tests; `intake_int.rs` I006 cases; `issue_cleanup_int.rs` I005 case |
| Drop removal | `intake_pass` Dropped branch | remove `.md` | remove `.md`, `discard` folder | direct call | `intake_int.rs` drop test asserts folder gone, and kept while `Proposing` |
| Closed removal | `forget_closed_sources` | remove `.md` | same for keys from `.md` files and image folders, then `discard` | direct call | `intake_int.rs` closed-issue test, including a folder without a snapshot |
| Run-end removal | release | `discard(apps/<key>)` | also `discard(sources/issue-images/<key>)` | direct call | `issue_cleanup_int.rs`: folder gone after a successful end; in place after a failed ending save; sprint-plan inputs with the release's move failed |
| GitHub tracker reads | `GitHubApi::open_issues`, `issue_comments` | `vnd.github+json` | `vnd.github.full+json` | accept parameter on the read | `tracker_contract.rs` asserts the header and parsed images |
| GitHub retry render | `GitHubApi::image` for a link without `signed` | none | `POST /markdown` with the repository as `context` | direct call | `tracker_contract.rs` asserts the request body and the unauthenticated GET |

### Main Components

#### HTTP transport
- **Responsibility**: return any response's body as bytes, and keep credentials on the first request.
- **Interface**: `Response.body: Vec<u8>`. `Ureq::send` reads the whole body with no size limit (`body_mut().with_config().limit(u64::MAX).read_to_vec()`). Bodies come only from the tracker, GitHub, Slack and the release host. `Ureq::new` sets `redirect_auth_headers(RedirectAuthHeaders::Never)` explicitly, so the policy does not rest on a library default.
- **Dependencies**: none new.

#### Tracker adapters
- **Responsibility**: find the images the tracker hosts in each issue's text, and fetch one with the tracker's own access.
- **Interface**: `TrackerIssue.images`, `Tracker::image`. `TrackerImage { link: String, signed: Option<String> }`. `link` is the image's URL exactly as written in the raw text. It contains no whitespace and none of `<>()"'`, and it is the key the factory files, lists and retries the image by. `signed` is a URL from this read that needs no credential (GitHub only).
- **GitHub images**: for the issue body and each comment, read the `src` values of `<img>` in `body_html` (HTML-unescape `&amp;`). A `src` on `https://private-user-images.githubusercontent.com/` is a signed upload. Take the uuid (8-4-4-4-12 hex) from its URL path. `link` is the first URL in the raw `body` on `https://github.com/user-attachments/assets/` or `https://user-images.githubusercontent.com/` whose path contains that uuid, and `signed` is the `src`. A `src` on `https://user-images.githubusercontent.com/` is a legacy upload: `link` is that URL when the raw `body` contains it, and `signed` is none. A `body_html` image with no such link, or on any other host, is not listed. GitHub's renderer decides what is an image, so code, plain links and reference definitions need no rule of the factory's own.
- **Linear images**: for the description and each comment body, each URL in markdown image syntax `![<alt>](<url>)` or `![<alt>](<<url>>)` that starts with `https://uploads.linear.app/`, matched by one regular expression. `signed` is none. A match inside a code span lists that upload too. Listing it changes no text, and the upload is the issue's own.
- Images are listed once per `link`, in order of first appearance, description first.
- **`image(image)`**, GitHub:
  - With `signed` present, it sends a GET to `signed` with no authorization header.
  - For a `link` on `https://user-images.githubusercontent.com/`, it sends a GET to `link` with no authorization header.
  - For a `link` on `https://github.com/user-attachments/assets/` without `signed`, it sends `POST /markdown` with `{"text": "![](<link>)", "mode": "gfm", "context": "<owner>/<repo>"}` and the API's authorization. It takes the first `<img src>` of the returned HTML on `https://private-user-images.githubusercontent.com/` and sends the GET as in the first case. HTML without such a `src` answers `HttpError`, so the image stays not downloaded and is retried. The request names only the link, so it works whether or not the issue still shows the image.
  - Any other link answers `HttpError` without a request.
- **`image(image)`**, Linear: a GET to a `link` on `https://uploads.linear.app/` with the authorization header `query` builds, shared through one helper. The OpenIssues query sends no `public-file-urls-expire-in` header, so the text and its hash stay stable.

#### Images (daemon, `crates/daemon/src/images.rs`)
- **Responsibility**: fetch and convert images off the loop, and name, store and index them on the loop.
- **Folder**: `sources/issue-images/<key>/` (`Store::source("issue-images/<key>")`), beside `sources/issues/`, so the planner's enumeration of `sources/issues/` never includes an image or an index.
- **Worker** `fetch(tracker: &dyn Tracker, ovenspring: &Path, key: String, image: TrackerImage) -> Fetched`: runs on its own thread for one link and touches no file. It calls `tracker.image`, accepts a 2xx response whose `content-type` is `image/*`, and for SVG, BMP and TIFF has a child `ovenspring convert-image` process draw the PNG copy (Security Considerations › Input Validation). It returns the bytes, the extension and the PNG bytes, or the error. A daemon that stops leaves the thread to end with the process; nothing it held is on disk.
- **File name**: the first 16 hex characters of `sha256(link)`, then the extension from the response's `content-type` `image/<subtype>`. `jpeg` maps to `jpg` and `svg+xml` to `svg`. Any other subtype gives its leading `[a-z0-9]` characters (at most 10), or `img` when there are none. The name holds no tracker-supplied characters, so a hostile link cannot choose the path. Bytes are written through `write_source` (staged in `sources/staging/`, then renamed).
- **PNG copy**: for `image/svg+xml`, `resvg` draws the SVG to PNG bytes with system fonts loaded, so text is drawn. PNG, JPEG, GIF and WebP data embedded as `data:` URLs is drawn too (`raster-images`). The drawing is scaled down to at most 2048 pixels on its longer side. `usvg::Options.image_href_resolver` keeps the default `resolve_data` and sets `resolve_string` to return `None`, so no file or URL the SVG names is read. For `image/bmp` and `image/tiff`, `image` decodes and encodes PNG. A conversion that fails counts as a failed download, so the line stays not downloaded and is retried.
- **Index** `sources/issue-images/<key>/index-<h16>.md`, where `<h16>` is the first 16 hex characters of `sha256(render())` for the text the index is written for: written only by the daemon, through a temporary file and a rename. It starts with a fixed heading and a short text telling the agent to open the listed file to see the image the issue shows at that link, and that a line not downloaded yet is filled in by the factory once the image is stored. Then comes one line per image link, in the issue's order: `- <link>: <absolute path>` (the PNG copy where one exists) or `- <link>: not downloaded`. The daemon reads only the index bound to a current snapshot. A line is read only when it starts with `- ` and its link passes the adapter's prefix check. A link holds no whitespace, so the line splits at its first `": "`. Requester text never enters this file except as links the adapter extracted and validated.
- **Pointer line**: for an issue with images, the snapshot is `render()`, a blank line, and one fixed sentence that names `index-<h16>.md`'s absolute path and says it lists the issue's images as local files. The line is the same in every write of the same text. The snapshot is one file written in one rename, so it always names the index written for its own text. The exact wording of the line and the index text is agent-facing and reviewed with the change (approvals).
- **Binding check** `bound_index(key)`: the index of `<key>.md` is `index-<h>.md` when the file's bytes end with a blank line and the pointer line naming `index-<h>.md`, `<h>` is the first 16 hex characters of `sha256` of every byte before that ending, and the index file exists. The ending's length is fixed for a key, so the check takes the fixed-length suffix and compares it. It is a hash comparison over the whole text. The daemon never parses the requester's text, and text that only looks like a pointer line cannot pass the check unless the daemon wrote an index for exactly the text before it. A snapshot without that ending, every snapshot written before this change included, binds no index.
- **Prune**: after an unselected snapshot with images is written, delete every file in the folder that its index does not name, other `index-*.md` files included (a named PNG copy keeps its original), and `*.part`. These are at most a few files per issue, deleted on the loop like the snapshot removal. After an unselected snapshot without images is written, the folder, when it exists, is moved aside with `Daemon::discard`.

#### Snapshot publication and image work (daemon, `intake.rs`, `lib.rs`)
- **Responsibility**: write each snapshot when intake writes it today, with its index; keep a selected snapshot together with its own index; run image work off the loop and store its results only into the index a current snapshot names.
- **Publication**: the entries of a new index come from the index bound to the key's current snapshot: a link it names a file for keeps that file, every other link is not downloaded. A key with no current snapshot, or whose snapshot binds no index, starts with every link not downloaded, so a folder that outlived its snapshot counts as nothing. Write order: `index-<h16>.md`, then `<key>.md`, then prune. A failure at any step leaves the previous snapshot whole, still bound to its own index, and every file the folder held; the error propagates as `write_source`'s does today, and the next pass writes again. For an image-free write: `<key>.md`, then the folder move. A failed move leaves a published snapshot that binds no index, so the folder's files count as nothing, and the next pass's write moves it aside again or prunes it.
- **Start** `start_image_run`, each pass after `intake_pass` and after each `take_image_run`, while no `image_run` is running: it reads the not-downloaded links of every snapshot under `sources/issues/` with a bound index, as they are when the request starts, so a link a later write or removal took away is never requested. This covers selected keys, including held and excluded ones (AC-081), because it reads the state directory, not the intake list. `image_requests` (`intake::ImageRequests`) counts successful tracker reads and records, per link, the count at its last request; it picks one link: the first never requested, else the one last requested before the latest successful read and longest ago, else none. The link's `signed` comes from the key's issue in the current `tracker_issues` when that read lists the link; otherwise it is none, and GitHub renders the link. So a new link is requested in the pass that publishes it, or as soon as the running work finishes, a failed one once after each read that came after its request, and a link that keeps failing while its requests span reads never keeps another link from its turn. A link no longer pending is forgotten. Nothing is retained across a restart: after one, every not-downloaded link is requested again.
- **Take** `take_image_run`, each pass, when the worker has finished: for each successful result, `bound_index(key)` is read again. When it still lists the link as not downloaded, the image (and PNG copy) is written through `write_source`, and then that one index line is rewritten the same way. Otherwise the result is discarded: the snapshot changed to text without that link, was removed by a drop, a close or a run's end, or the line was filled already. This is the admission check: only a published, current snapshot's index receives files. An index line rewrite during `Proposing` changes no snapshot and nothing under `sources/issues/`; it turns "not downloaded" into the file, as for a selected issue during its run.
- **Selected keys**: a selected snapshot is never written. Image work reads and rewrites only its bound index, so an index written for text the lead never selected is never acted on. A selected key without a bound index, or whose bound index has no not-downloaded entry, costs no request.

#### Dependency policy (`deny.toml`)
- `[licenses].allow` gains `BSD-2-Clause` (`arrayref`, used by `tiny-skia`, which every `resvg` configuration includes) and `Zlib` (`foldhash`, `slotmap`, through the font stack). Both are permissive, with obligations no wider than the MIT and BSD-3-Clause licenses the list already allows.
- `[bans].skip` gains two entries, each with its reason, in the existing style:
  ```toml
  # png 0.18.1 (the image crate's PNG encoder and resvg's tiny-skia) still depends on miniz_oxide
  # 0.8 while flate2 (ureq) uses 0.9.
  { name = "miniz_oxide", version = "=0.8.9" },
  # fontconfig-parser 0.5.8 (resvg's system font loading on Linux) still parses with roxmltree 0.20
  # while usvg uses 0.21.
  { name = "roxmltree", version = "=0.20.0" },
  ```
- With exactly these entries, the gate passes (Assumed Behaviors). The implementation uses the versions and features the probe used, unless a newer version older than 7 days removes a skip entry.

#### Documents this design amends
- `docs/design/issue-filter-design.md` § Selected Design, Publication pass (the table's "written with `render()`" rows) and § Output Comparison ("snapshot text equals `render()`"): the snapshot is `render()`, followed by a blank line and the pointer line only when the issue has images the tracker hosts, as `docs/design/tracker-issue-images-design.md` § Data Contracts, Snapshot and index states. The comparison for an image-free issue stays equality with `render()`.
- `docs/design/issue-tree-intake-design.md` § Acceptance Criteria (the flat-tree criterion): "the same snapshots as today" refers to that shared snapshot contract.
- The executor makes these edits with the implementation; no other statement of either document changes.

### Selected Design

The adapters own tracker HTTP and authentication. Each read reports, with each issue, the images the tracker hosts by the link the requester's text carries, and a credential-free URL when the read has one. An adapter fetches an image on request. GitHub always fetches through a credential-free URL: the one from the current read, the legacy URL itself, or one its Markdown API renders from the stored link. Linear fetches the link with its own key. The daemon owns publication and its own state. Intake publishes, removes and guards snapshots exactly as today. A snapshot is the requester's text as `render()` produces it today, plus one line naming its own index when the issue has images, written through a temporary file and a rename after that index. The index and the images live in `sources/issue-images/<key>/`, outside the folder the planner reads. Each new index starts from the files the previous bound index named, with every other link not downloaded. A worker thread, one at a time, fetches and converts the not-downloaded links of the indexes current snapshots name; it writes nothing. When it finishes, the loop writes each image and fills its index line only if the index the key's current snapshot names still lists it as not downloaded. The daemon trusts only that bound index, found by a hash check over the snapshot, never by parsing the requester's text. A selected snapshot is never written. The drop and close paths remove the snapshot and then move the folder aside, under the existing `Proposing` guard. At run end the ending save removes only the snapshot, as today, and the release moves the folder aside with the run's other folders.

Added design surface:

- **Addition**: `Response.body` as bytes, read without a size limit.
  - **Current evidence**: images are binary. `read_to_string` fails on them and reports `Transient NoConnection` (`http.rs:183-188`).
  - **Lower-surface insufficiency**: a second transport method would duplicate the request path that every `Transport` implementation and test double already owns. GH-163, the Slack image issue in this sprint, needs the same binary read.
  - **Subtraction result**: no image can be downloaded, so FR1 is unmet.
- **Addition**: `TrackerImage`, `TrackerIssue.images` and `Tracker::image`.
  - **Current evidence**: only the adapter holds the credentials and knows the tracker's URL forms (ADR-0007). Only the daemon knows which issues are published, selected or dropped (AC-072, AC-074).
  - **Lower-surface insufficiency**: downloading inside `open_issues` would fetch images for dropped and held issues, breaking AC-072, and would block the loop. Rewriting `body` in the adapter would change the filter hash on every poll, because signed URLs change, breaking AC-073.
  - **Subtraction result**: FR1 (no route to the bytes) or FR3 becomes unmet.
- **Addition**: the index file named by the text's hash, the pointer line, and the binding check.
  - **Current evidence**: the agent must be told which file is which image (FR1). The snapshot must stay as selected (AC-074). Requester text can contain anything, including text that looks like a factory section, so the daemon cannot read its own state back out of the snapshot's text (an earlier review's I006). Index and snapshot are two files, and no rename publishes both: with one fixed `index.md`, a failed snapshot write leaves the old text beside the new index, and a selection in that window freezes a pair that disagrees (I006). A fixed index also outlives a failed release, so a later snapshot could pick it up (I005).
  - **Lower-surface insufficiency**: the folder alone gives the agent files without saying which link each one is. A section inside the snapshot shares the file with requester text. Without the pointer line, an agent reading the snapshot does not know the index exists. A fixed index name cannot tell which text an index was written for. Naming the index by the text's hash moves that binding into the one file written in one rename, the snapshot. The index is also the only record of what is stored and what is still to fetch, so no other daemon state decides it, and a restart loses nothing.
  - **Subtraction result**: the agent cannot tell which file shows which image, or cannot find them, so FR1 is unmet. Or a retry acts on an index that is not the selected text's, or an old run's files count as stored, so AC-074 and FR2b are unmet. The index is also the retry list (FR2a).
- **Addition**: the folder `sources/issue-images/<key>/` beside `sources/issues/`, its removal on drop and close, and its discard at the release.
  - **Current evidence**: agents need local files. Dropped and closed issues must be unreadable (AC-072). The planner reads `sources/issues/` whole (`sprint.rs:156`), and from the ending save until new content is published it must find no input of the ended run there (issue-record-lifetime-design §§1–2, 8); the release that removes the folder can be delayed by a recovery or fail at its move (review Conflict-001). The release already discards the run's folders.
  - **Lower-surface insufficiency**: a folder inside `sources/issues/` stays planner input until the release succeeds. Removing it in the ending save adds a second fallible step there, and either order leaves the snapshot or its images unreadable when the second step fails. Beside `sources/issues/`, the images reach the planner only through a snapshot's pointer, and the ending save already removes that.
  - **Subtraction result**: ended or dropped issues' images stay readable or planner input, so FR2, AC-072 and the lifetime invariant are unmet.
- **Addition**: the worker thread (`image_run`), its take on the loop, and `image_requests`.
  - **Current evidence**: each request can block its thread for up to 60 s, and a GitHub retry makes two (`http.rs:121-124`). The loop must act on a changed item within 5 seconds (factory-core-design), and slow work already runs off it with a result the pass takes (`FilterRun`, `delete_off_the_loop`; review Conflict-002).
  - **Lower-surface insufficiency**: any request on the loop can block it past the bound; a time budget only limits how many start. The worker writes nothing, so every file and index change stays on the loop, where intake's publication, drops and the release run, and no lock or cross-thread file rule is needed. Without `image_requests`, a link that fails would be requested again in every pass. Recording per link the read count at its last request gives the retry cadence with no failure count: a link is requested again only after a read newer than its request, a link never requested goes first, and the retry waiting longest goes next, so a slow failing link never keeps another from its turn.
  - **Subtraction result**: the loop blocks on image requests (responsiveness unmet), or a failing link is requested continuously.
- **Addition**: retry of not-downloaded images, with the GitHub route through the Markdown API.
  - **Current evidence**: selection stops all writes to a snapshot (`intake.rs:397`), so a transient failure would otherwise keep the image from the whole run. Held or excluded issues leave the intake list (`intake.rs:327-346`, AC-081). A GitHub signed URL lasts about 5 minutes, so a stored one cannot serve a later retry. AC-074 keeps the content the lead selected after later tracker edits, so the requester removing the image from the issue does not end the run's need for it (I007). `POST /markdown` signs a stored link with the repository as context, independent of the issue's current content (Assumed Behaviors).
  - **Lower-surface insufficiency**: retrying from the current intake list misses held and excluded issues. Re-reading the issue for a fresh signed URL fails once the requester removes the image. Fetching the upload link with the token fails for fine-grained tokens on private repositories (python-github-backup). The render is one request with the token the factory already holds and a permission its fine-grained setup already requires.
  - **Subtraction result**: a transient failure, or a later edit, keeps the image from the agents for the run, so FR1, FR2a and AC-074 are unmet.
- **Addition**: full+json on the GitHub tracker reads, and the signed URL as the download.
  - **Current evidence**: `body_html` is the documented field, and it decides what GitHub renders as an image. Its signed URL serves the image without credentials. An image uploaded before 2023 appears there under its unsigned legacy URL, which also serves without credentials.
  - **Lower-surface insufficiency**: finding images in the raw markdown needs the factory's own rule for what an image is. The raw upload link needs a credential, and fine-grained tokens are refused it on private repositories. Rendering every image through the Markdown API on first download would add one request per image on every new issue, where the read already carries the signed URL.
  - **Subtraction result**: GitHub images are found by a factory-owned markdown rule or fetched by a route fine-grained tokens cannot use, so FR1 is at risk.
- **Addition**: the PNG copy of SVG, BMP and TIFF images (`resvg`, `image`), and the `deny.toml` entries they need.
  - **Current evidence**: GitHub accepts SVG in all contexts, and also lists BMP and TIFF. No supported agent CLI shows these as pictures (Assumed Behaviors). The probe shows text and embedded pictures drawn, and external files not read. The gate fails on four license and duplicate findings without the entries and passes with them.
  - **Lower-surface insufficiency**: storing the file as served gives the agent SVG source text, or bytes it cannot view. No launch option makes a CLI draw them. Both crates are pure Rust and need no system library. Every `resvg` configuration includes `tiny-skia` and therefore `arrayref`, so no feature choice avoids the BSD-2-Clause entry. Each skip entry names a dependency that still pins an older major, as the existing entries do.
  - **Subtraction result**: a diagram or bitmap the tracker accepted reaches the agent as text or bytes, not as a picture, so FR1 is unmet for it. Without the `deny.toml` entries, CI fails.

Removed in this revision, with the condition that no longer holds: the "every image tried before a snapshot is written" condition and the in-memory download record (publication keeps the issue-filter design's timing, review Conflict-004; an image newly listed is requested in the same pass, and the index line fills when it is stored), and `Timing.image_budget` with its failure-count ordering (no image work runs on the loop, Conflict-002).

### Data Contracts

#### TrackerImage

```yaml
Contract: ovenspring_integrations::tracker::TrackerImage { link: String, signed: Option<String> }
Input: produced by the adapter from one tracker read, or by the daemon from an index line (signed from the current read when it lists the link, else none)
  Preconditions: link occurs in the raw body or a comment body (from a read); link is https on an allowed prefix and holds no whitespace or <>()"'
Output:
  Guarantees: link is stable across reads of the same text; signed may change on every read (GitHub)
Invariants:
  - images never enter FilterInput
```

#### Tracker::image

```yaml
Contract: fn image(&self, image: &TrackerImage) -> Result<http::Response, HttpError>
Input: a TrackerImage
Output:
  Type: 2xx Response (status classified by http::check) with the content-type header and body bytes
  On Error: HttpError as today (Transient / Status / Decode); a link the adapter does not fetch → HttpError without a request;
            GitHub render HTML without a private-user-images src → HttpError (Decode)
Invariants:
  - called only from the image worker thread, never on the daemon loop
  - GitHub: image GETs go only to a signed private-user-images URL or a user-images URL, with no authorization;
    a user-attachments link without signed costs one POST /markdown (the API's authorization) first; it does not depend on the issue's current content
  - Linear: only https://uploads.linear.app/ links, with the query's authorization
  - no redirected request carries authorization
```

#### Snapshot and index

This is the shared snapshot contract the issue-filter and tree-intake designs refer to.

```yaml
Contract: sources/issues/<key>.md, sources/issue-images/<key>/index-<h16>.md, sources/issue-images/<key>/<hex16>.<ext>
Output:
  Guarantees: each file on disk is always complete (previous or new, never partial).
    <key>.md is render() byte for byte (for a selected issue: as selected), followed, when the issue has images
    the tracker hosts, by a blank line and the pointer line naming index-<h16>.md's absolute path, h16 = sha256(render())[:16].
    An issue without such images has render() alone, as before this change.
    sources/issues/ holds only <key>.md files.
    The index a snapshot names exists, was written for that snapshot's text, and has one line per image link of it;
    each path it names is an existing, complete file.
    After a successful write of an unselected snapshot with images, the folder holds only its index and the files the index names;
    after a successful write without images, the snapshot binds no index, and the folder is moved aside after the write.
Invariants:
  - the daemon reads <key>.md only through the binding check (a hash comparison), never to parse requester text
  - only the bound index counts as stored images, drives a request, or receives a result
  - a selected <key>.md is never written; its bound index changes only a not-downloaded entry
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|---|---|---|---|---|---|
| `body`, `comments[].body` | adapter → FilterInput, snapshot | preserved | filter JSON as today; `render()` text | as today | original tracker text, so the hash and the requester text are stable |
| `images[].link` | adapter → index line | preserved | `- <link>: <absolute path>` or `- <link>: not downloaded` | the agent opens the path; the daemon splits at the first `": "`, rechecks the link's prefix, and requests `not downloaded` links | file stem is `sha256(link)[:16]`; the index name is `index-` and `sha256(render())[:16]` |
| `images[].signed` | adapter → worker → `Tracker::image` | preserved | URL | — | never written to disk or logs beyond the transport's error message |
| image bytes | worker → loop → file | preserved | bytes as downloaded; PNG copy for SVG, BMP, TIFF | the agent CLI's image reader by extension | extension from `content-type` |

### State Transitions and Invariants

```yaml
State Definition (per image link of a key's current snapshot):
  - not downloaded: listed so in the bound index
  - stored: named with a file in the bound index
State Transitions:
  link newly listed by a publication → not downloaded (or stored, when the previous bound index named its file)
  not downloaded, chosen by image_requests, no worker running → requested by a worker; the read count at the request recorded in image_requests
  worker result ok, bound index still lists it not downloaded → stored (file written, then the line)
  worker result ok, otherwise → bytes discarded
  worker result error → not downloaded; requested again only after a successful tracker read that came after its request, once every link not yet requested has had its turn
  stored → successful unselected snapshot write, image no longer in the issue → file pruned
  any → drop | closed outside run (outside Proposing) | release after run end → folder discarded
  folder no current snapshot binds (failed release, failed move) → its files count as nothing;
    next unselected write with images → pruned; next write without images → moved aside after the write
  any → ending save fails → folder unchanged
System Invariants:
  - every path in an index names a complete file
  - a snapshot names exactly the index written for its own text
  - no image file or index is under sources/issues/
  - no image is requested for a link that no current snapshot's bound index lists as not downloaded
  - no image request, render or conversion runs on the daemon loop
  - no file is counted as stored unless the current snapshot's bound index names it
  - a selected snapshot is never written
  - publication, removal and their Proposing guard are those of the issue-filter design
```

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---|---|---|---|---|
| External | network failure, 403/404, 5xx, a failed GitHub render or render HTML without a signed `src` | `Tracker::image` returns `HttpError` on the worker | the line stays not downloaded; requested again after the next successful read | the agent sees "not downloaded" for that image until a later attempt stores it |
| Validation | `content-type` not `image/*` (for example a sign-in page), or a conversion that fails, the converter process ended by its memory budget included | content type check, the converter's failed exit on the worker | same as above | same as above |
| Worker thread panics | a decoder bug | `JoinHandle::join` returns `Err` | the run's links stay not downloaded; requested again after the next successful read | as above |
| Infrastructure | cannot write an image, the index or the snapshot (temporary file or rename), or remove the snapshot on drop or close | `io::Error` | propagated as `DaemonError`, like `write_source` today; the previous snapshot stays whole and every file the folder held stays; the next pass writes again (a result's line stays not downloaded and is requested again after a read) | none beyond today's |
| Infrastructure | discarding the folder fails (drop, close, release, after an image-free write), or its deletion in `removing/` fails | `io::Error`; `take_removals` | drop, close and image-free write: `cleanup-error`, the pass continues, and the next pass that removes or writes the key's snapshot moves it again; release: `cleanup-error`, like `apps/<key>`; the leftover counts as nothing, is outside `sources/issues/`, and goes at the key's next snapshot write or the next close pass | none: no current snapshot names the files |

An image failure does not raise the tracker's unreachable or refused notices. Those notices describe reading the tracker, and that read succeeded. The index shows the degraded result.

A failure between writing the new index and writing the new snapshot leaves the previous snapshot bound to its own index, which is untouched. The new index is named for text no snapshot holds, so nothing reads it, and the next successful write prunes it. When the lead selects the issue in that window, the run keeps the previous text with the index written for it, the same text a failed `write_source` leaves today.

## Implementation Plan

### Implementation Approach

**Selected Approach**: Hybrid. One foundation step first (bytes in `Response`), then the vertical slice through one tracker, then the second tracker.
**Selection Reason**: every slice depends on reading bytes. Both tracker routes are observed, and the conversion route and the dependency gate were proved by the probe, so the order follows dependencies.

### Technical Dependencies and Implementation Order

1. **`Response.body` as bytes, no size limit, explicit redirect authorization policy**
   - Technical Reason: every download needs it.
   - Prerequisites / Dependent Elements: all `Response` readers and test transports. The existing suites prove no behavior change. The redirect test proves the policy.
2. **`TrackerImage`, `Tracker::image`, `RecordingTracker.image`; `images.rs` (worker, naming, storing, PNG copy, index, binding check, prune) with `resvg`, `image` and the `deny.toml` change**
   - Technical Reason: the contract both adapters and the daemon meet. The conversion fixtures and `check-dependencies.py` run here, so the probe's result is confirmed in the repository first.
   - Prerequisites / Dependent Elements: 1.
3. **Daemon: `write_source` through a temporary file, publication with index and pointer, the folder move after an image-free write, `start_image_run` / `take_image_run`, `image_requests`, folder removal on drop, close and release; the two design-document amendments**
   - Technical Reason: delivers FR1, FR2, FR2a, FR2b and FR4 end to end against `RecordingTracker`, and the responsiveness test.
   - Prerequisites / Dependent Elements: 2.
4. **GitHub adapter (full+json reads, uuid pairing, legacy URLs, `POST /markdown` render for a link without `signed`)**
   - Prerequisites / Dependent Elements: 2.
5. **Linear adapter (image syntax, fetch with the query's authorization)**
   - Prerequisites / Dependent Elements: 2.

### Migration Strategy

None. Existing snapshots without images stay valid. An unselected issue's next publication writes the index and appends the pointer line, and the images follow. A selected snapshot written before this change does not end with a pointer line bound to an index, so nothing is requested for it, and it stays byte for byte as selected (AC-074), whatever its text holds.

## Security Considerations

- **Authentication & Authorization**: tracker credentials stay in the daemon process. No GitHub image request carries a credential. The GitHub token goes only to the API, as today, including the retry's `POST /markdown`. Linear's authorization header goes only on a first request to a URL starting with `https://uploads.linear.app/`.
- **Destinations**: the daemon starts an image request only to `https://private-user-images.githubusercontent.com/`, `https://user-images.githubusercontent.com/` or `https://uploads.linear.app/`, matched as an exact URL prefix. Tracker text cannot name any other first destination. A redirect is followed only when that host answers with one: up to ureq's 10, never with authorization (`RedirectAuthHeaders::Never`, set explicitly).
- **Input Validation**: image links come from tracker text, or from the daemon's own bound index. Any link read from the index must still pass the prefixes above. File names derive from a hash of the link, so tracker text cannot choose a path. Only `image/*` responses are stored. The SVG renderer draws at most 2048 pixels on the longer side. Every PNG copy is drawn in a child process, `ovenspring convert-image <extension>` (the image on stdin, the PNG on stdout), because drawing an untrusted image can take memory or stack the renderer does not bound (nested SVG canvases and layers, an embedded picture decoded whole): what the drawing exhausts ends that process, and the download counts as failed, so the line stays not downloaded and is retried. The child's global allocator (the `cap` crate over the system allocator) counts the size of each live Rust allocation, and `convert-image` limits that count to 1 GiB before it reads the image, on every platform: room for the transient read of the largest system font file while fonts load (fonts are read into memory, not mapped), the 2048-pixel canvas (16 MiB) with the layers the renderer stacks on it, or one picture decoded whole: a BMP or TIFF within the 512 MiB the `image` crate's default allocation bound allows, or a picture embedded in an SVG at its own size, so an embedded picture that fits the budget is drawn. A drawing past it fails its allocation and ends the child. The count is of requested sizes: when the system allocator moves a growing buffer, the old storage is held for that moment without being counted, so the child's memory can pass 1 GiB by at most the size of the buffer being moved, below 2 GiB. A hostile image therefore never takes the host's memory from the daemon without bound. The daemon's own commands set no limit. It loads no external resource: `resolve_string` returns `None`, so an `href` to a file path or URL is neither read nor fetched, and only `data:` content inside the SVG is decoded.
- **Sensitive Data Handling**: the GitHub signed URL is a short-lived credential. It is not written to the snapshot, the index or events. A transport error message may contain it, as it does for other URLs today. It expires in about 5 minutes. Images are the issue's own content and stay in the state directory, which agents already read.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---|---|---|
| Redirect handling | No (the real `Ureq` against two local `TcpListener` servers) | The policy is ureq's runtime behavior, which `Recorded` cannot exercise |
| PNG conversion | No (the real `resvg` and `image` on fixture SVG, BMP and TIFF files) | Whether the agent gets a picture is the behavior under test |
| GitHub/Linear HTTP | Yes (`Recorded`, with a bytes route added) | Adapter contract tests check headers, URLs and parsing without a live connection |
| Tracker in daemon tests | Yes (`RecordingTracker` serving image bytes, failing, or holding a request until the test releases it, and recording each `image` call) | The daemon's publication, image work, retry and removal are the subject; the file system and the worker thread stay real |
| File system | No | Image files, the index, `.part` files and folders are the observed outcome |

### Data Layer Testing Strategy

N/A. There is no database. State files are observed on the real file system in a temporary state directory.

### Integration Verification Points

- Intake end to end: snapshot text and index for an issue with images in its description and a comment; after the worker's result is taken, the files and the filled index lines.
- A filter-verdict pass that admits a new issue with an image publishes its snapshot (pointer line, index listing the image not downloaded), lists the issue as open and raises `IssueOpened`, as an image-free issue does; the image is requested by a worker started in that pass, and a later pass fills the line.
- Responsiveness (Conflict-002): `RecordingTracker` holds an `image` request open. While it is held, a tick returns, a board item finished during the request is taken in on that tick, and a tracker poll publishes another issue. Releasing the request lets a later tick store the image.
- Retry cadence: a failed image is not requested again before the next successful tracker read and is requested once after it; a repeated pass with nothing new makes no `image` call, and the filter runs once (AC-073).
- Retry order: while `RecordingTracker` holds a failing request for A across successful reads, B, never requested, goes before A's retry. With reads failing from then on, B's failure is taken in, A has its retry, and B is not requested again until a newer successful read.
- Converter budget: an SVG of 80 nested opacity groups on a 2048-pixel canvas ends the converter at its memory budget; its line stays not downloaded, and the issue's next image is stored.
- I007: a selected issue whose image failed once is then held (assigned to a person), so it leaves the intake list. After the next read, `image` is called for it and the image is stored. Only that index line changes, and the snapshot is byte-identical. In a second case the requester also removes the image from the issue after selection, and `RecordingTracker`'s next read no longer lists it. The stored link is still requested (no `signed`) and stored, and the snapshot is byte-identical. At the adapter, `tracker_contract.rs` shows a user-attachments link without `signed` producing exactly one `POST /markdown` with the link and the repository as `context`, then a GET to the returned signed `src` with no authorization, and no issue or comments read. Render HTML without a signed `src` gives an error, not a download.
- Stale result: while `RecordingTracker` holds the request for image A, the tracker's text changes so A is gone and the unselected snapshot is rewritten. Released, the result writes no file, and the new index names no file for A. In a second case the filter drops the issue while the request is held; the result writes nothing, and no `sources/issue-images/<key>/` remains.
- I006, failed write then selection: an issue's image A fails, and its snapshot is published listing A as not downloaded. The tracker then shows image B instead, and the snapshot's rename fails (`<key>.md.tmp` occupied by a directory) after `index-<hB>.md` was written. The issue is then selected and the obstruction removed. On the next polls, `image` is called only for A, never for B. A is stored in `index-<hA>.md`, the snapshot is byte-identical and still names `index-<hA>.md`, and `index-<hB>.md` is never read or rewritten.
- I006, forged ending: a selected snapshot written in the old form, whose requester text ends with lines that copy a pointer line and an index (`- https://github.com/user-attachments/assets/<uuid>: not downloaded`), and with no folder for it. After polls, no `image` call is recorded and the file is byte-identical. `images.rs` unit tests: `bound_index` accepts the daemon's own ending only when the hash matches the text before it and the index exists, and rejects a copied ending whose hash does not match.
- I006, image-free write fails, then selection: a published snapshot binds `index-<hA>.md`, which names image S's stored file and lists image A as not downloaded. The tracker's next read shows the issue with both images removed, and the snapshot's rename fails. The folder is not moved: `index-<hA>.md` and every file in it are still there, and the snapshot is byte-identical. The issue is then selected and the obstruction removed. After the next read `image` is called for A only, A is stored in `index-<hA>.md`, and the snapshot is still byte-identical.
- `Proposing` (Conflict-003): with the sprint in `Proposing`, a drop verdict for a published image-bearing candidate is taken; its snapshot and `sources/issue-images/<key>/` both remain. On the pass that leaves `Proposing`, both are removed.
- The drop and close paths remove the folder. The close path also removes a folder without a snapshot.
- Run end and planner inputs (Conflict-001) at `issue_cleanup_int.rs`: after a successful ending save and release, the snapshot and folder are gone. With the release's discard of the image folder failing (unix: `removing/` write permission cleared), `cleanup-error` is reported; a sprint-plan item filed then has `sources/issues` among its refs, and no file under it belongs to the run, and no image file is under it at all. With the snapshot's removal made to fail, the ending save fails and the folder is unchanged.
- I005 at `issue_cleanup_int.rs`: continuing the failed-release case, the tracker still lists the issue open and the key is admitted again with the image in its text, `RecordingTracker` serving different bytes. The old folder's index and file are not counted: the new index lists the image not downloaded, the publication prunes the old files, the image is requested, and the stored file's content equals the new bytes. In a second case the key is admitted again without the image; the image-free snapshot is published, and after restoring the permission, a pass leaves no `sources/issue-images/<key>/`.
- A failed snapshot write after the new index was written leaves the previous snapshot byte-identical and every file in the folder in place. The next successful write prunes the unnamed files and `.part` files.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: for an admitted issue, each tracker-hosted image's bytes are stored, with a PNG copy for SVG, BMP and TIFF, and the index the snapshot names gives the file for each link. The snapshot is today's render plus a pointer line, published when intake publishes today. A not-downloaded image is requested again after each successful read until stored, whether or not the issue still shows it. Nothing but the index bound to the current snapshot decides what is stored or requested. A selected snapshot is never written, and it always names the index written for its own text. The images stay until a drop, a close or the release, never under `sources/issues/`, and a folder that outlived its snapshot never reaches a later one. The filter input is unchanged. No image request or conversion runs on the daemon loop.
- **Verification method**:
  - `crates/integrations/src/http.rs` test: the real `Ureq` with two local servers, where the first answers 302 to the second. The second receives no `authorization`, and a non-UTF-8 body over 10 MB is returned whole.
  - `crates/daemon/src/images.rs` unit tests: naming, the index's writing and reading, including a line whose link fails the prefix check, the binding check, and pruning. Conversion of a fixture SVG with a text element, a BMP and a TIFF to PNG. The SVG's PNG has non-background pixels where the text is drawn, and decodes as PNG with the expected size bound. A fixture SVG whose only content is an embedded solid-color PNG (`data:image/png;base64`) yields a PNG of that color at the image's position. A fixture SVG whose `<image href>` names an existing local PNG file by absolute path yields only background pixels there. These are the probe's fixtures.
  - `crates/integrations/tests/tracker_contract.rs`: the GitHub full+json header on the two reads, and `body`/`body_html` uuid pairing for the issue and a comment. The signed GET has no authorization, and so does the legacy GET. A link without `signed` causes one `POST /markdown` (body `text`, `mode: gfm`, `context`) and then the signed GET, and render HTML without a signed `src` gives an error. Linear image syntax in the description and a comment, with the authorization header on the image GET. A link on another host makes no request.
  - `crates/cli/tests/intake_int.rs` with `RecordingTracker`: the Integration Verification Points above, other than run end.
  - `crates/cli/tests/issue_cleanup_int.rs`: run end, successful, failed, planner inputs with the release's move failed, and the I005 case.
  - The existing `intake_int.rs` and `sprint_int.rs` publication tests pass unchanged for image-free issues (FR4).
  - `.github/scripts/check-dependencies.py` and `cargo machete` pass with the two crates and the `deny.toml` change.
- **Verification timing**: per implementation order step.

### Early Verification Point

- **First verification target**: step 2, in the repository. The conversion fixtures and the dependency gate.
- **Success criteria**: the fixtures give the probe's pixels, and `check-dependencies.py` exits 0 with the `deny.toml` change as written.
- **Failure response**: the probe already passed both with the same versions and features. A failure there means the versions resolved differently. Pin the probe's versions (`resvg` 0.50.0, `image` 0.25.10, `png` 0.18.1) rather than changing the design.

### Output Comparison

- **Comparison input**: an issue whose description holds `![shot][upload]`, `[open original][upload]` and `[upload]: https://github.com/user-attachments/assets/<uuid>`, and the same image syntax in a code span and in fenced and indented code blocks. A comment holds a second image that fails. The state directory is `/tmp/state dir/` (with a space).
- **Expected output fields**: the snapshot equals `render()` of the same issue, a blank line, and the pointer line naming `/tmp/state dir/sources/issue-images/<key>/index-<h16>.md`, where `<h16>` is `sha256(render())[:16]`. After the worker's result is taken, the index holds `- https://github.com/user-attachments/assets/<uuid>: /tmp/state dir/sources/issue-images/<key>/<hex16>.png` and `- <second link>: not downloaded`.
- **Diff method**: string equality against `render()` plus the expected line, and against the expected index. A second case with no images compares equal to `render()` alone, and no folder exists.
- **Transformation pipeline coverage**: "tracker markdown → trim → sections" is unchanged, and the equality proves it. "Image → index line" is covered by this case and the intake integration test.

## Design Boundaries

- **Intentional limitations**:
  - An image in a format other than PNG, JPEG, GIF, WebP, SVG, BMP or TIFF is stored as served and listed, with no picture promised. GitHub documents no other image format. Linear documents none, and every Linear upload observed for this design was PNG. AVIF and HEIC decoders would be C libraries. A stored image larger than a CLI's own read limit (OpenCode: 20 MiB) is above GitHub's 10 MB image limit, so it can only come from Linear.
  - An image whose link the tracker permanently refuses stays listed as not downloaded. A tracker that refuses the bytes cannot supply them.
  - Images linked from hosts other than the tracker's own storage are not fetched. Agents meet them as today (the scope reading above).
  - Images added to a selected issue after selection are not applied (AC-074).
  - A snapshot is published before its images are stored, as intake publishes today. An agent that reads the index in the seconds before the worker's result is taken sees a line not downloaded yet; the index text says the factory fills it in.
  - The filter command receives the issue's text only, as AC-072 states. It judges admission and is not the work on the issue.
  - Attachments that are not images (PDF, video) are out of scope. GitHub does not render them as `<img>`, and Linear's are not in image syntax.
  - Images in a Slack reply are GH-163's scope. That issue reuses the byte `Response`.
- **Existing extension points used**: the `Tracker` trait (consumers: `crates/daemon/src/intake.rs` and `issues.rs` through `services.tracker.client`; `RecordingTracker` in CLI tests), and `Daemon::discard` (consumer: the release).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|---|---|---|---|
| Linear's editor stores an image in a form other than `![...](https://uploads.linear.app/...)` | Medium | Low | Only the Linear adapter's detection changes. The route, the daemon and the storage stay valid. A missed image stays a link, as today |
| The machine has no fonts for an SVG's text | Low: the PNG lacks that text, and the original SVG source is still in the folder | Low | `system-fonts` loads the platform's fonts. The index names the PNG |
| A worker busy with links that time out delays a newly published issue's images | Low: each request is bounded by the transport's 60 s timeout (two for a GitHub render), and a failed link is requested only once per tracker read | Low | The new issue's lines fill when the next worker runs; nothing on the loop waits |
| An agent reads an index in the seconds before its images are stored | Low: the line says not downloaded yet, and the worker starts in the publishing pass | Low | The index text tells the agent the factory fills the line in; later steps read it after the images are stored |
| GitHub's render does not sign a link for a fine-grained token, contrary to python-github-backup's documented behavior | Low: only a GitHub image whose first download failed is affected; it stays listed as not downloaded, so the agent sees it is missing, and the first download (the read's own signed URL) is unaffected | Low | The adapter treats unsigned HTML as a failed attempt. Only `GitHubApi::image`'s retry branch would change |

## References

- https://linear.app/developers/file-storage-authentication
- https://linear.app/developers/how-to-upload-a-file-to-linear
- https://docs.github.com/en/rest/issues/issues (media types)
- https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/attaching-files
- https://blog.github.com/changelog/2023-05-09-more-secure-private-attachments/
- https://opencode.ai/docs/tools/, https://opencode.ai/docs/attachments#formats
- https://code.claude.com/docs/en/tools-reference
- https://docs.rs/crate/resvg/latest
- https://raw.githubusercontent.com/linebender/resvg/v0.50.0/crates/resvg/src/image.rs, https://raw.githubusercontent.com/linebender/resvg/v0.50.0/crates/usvg/src/parser/image.rs
