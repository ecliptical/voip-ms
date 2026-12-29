# Development Guide

This document covers contributor and maintainer workflows for voip-ms.

## Regenerating the API surface

VoIP.ms periodically adds methods (WSDL) and revises its user-facing
documentation (response shapes, parameter notes, status codes). Re-run the
full refresh below whenever either changes -- and proactively every few
months even absent a known change, since the docs drift silently. The whole
process is mechanical; the judgment is in **reviewing the diffs** (see the
checklist) before committing.

### Inputs

`src/generated.rs` is produced by the `xtask` workspace member from four
committed inputs:

* `tools/server.wsdl` -- the source of truth for the method list, parameter
  names, and parameter types. Drives every `*Params` struct and `Client`
  method.
* `tools/api-responses.json` -- *generated* by `cargo xtask extract-responses`
  from the saved HTML docs. Holds four things:
  * `methods` -- the inferred response shape per method (→ `*Response`
    structs);
  * `param_docs` -- per-parameter descriptions mined from each method's
    `Parameters` cell, including `[Required]` markers, examples, and value
    constraints (→ `///` comments on `*Params` fields);
  * `param_notes` -- the paragraph some methods print flush left under their
    parameter table, about several parameters at once (the routing-string
    format, the `members` grammar). Not rendered as is: the generator writes
    the routing format on every routing field itself, and any other note is
    worked into a `param_docs` override;
  * `method_docs` -- each method's one-line summary (→ the lead `///` comment
    on both the `*Params` struct and the `Client` method). ~218 of 222
    methods carry one; the rest are simply absent in the source.
* `tools/param-docs.json` -- *written by* `cargo xtask gen`, not read by it: each
  params field's description exactly as `src/generated.rs` renders it
  (mined text with the overrides, flag rewording and routing format applied)
  and whether a caller must set it (`required`), for consumers that read descriptions from JSON. Never edit it; CI fails if
  it differs from what `gen` writes.
* `tools/api-statuses.json` -- *generated* by `cargo xtask extract-statuses`
  from the same HTML. The global error-code table (`status` string →
  description), rendered as the `ApiStatus` enum (one PascalCase variant per
  code + `Unknown(String)`, with `description()`/`is_documented()` lookups).
* `tools/api-response-overrides.json` -- *hand-edited* corrections to the
  above (per-path scalar retypes, added scalar fields the docs omit, a full
  shape replacement for a method the extractor can't parse or gets the
  structure of wrong, and status codes the docs' table omits).
  Never edit the generated `api-responses.json` / `api-statuses.json` by hand --
  fix the override file and regenerate. Each extract records a `digest` of
  what it wrote, and `cargo xtask gen` (so CI) fails when a file no longer
  matches it, because the next extract would silently drop the edit. The
  overrides schema lives in
  [xtask/src/overrides.rs](xtask/src/overrides.rs); see its module docs for
  the path grammar and the `enums` / `field_types` / `field_type_skip` /
  `additions` / `param_docs` / `undocumented_statuses` sections. Boolean-flag field names (typed `bool`, serialized to
  `1`/`0` or `yes`/`no`) are registered in
  [xtask/src/field_overrides.rs](xtask/src/field_overrides.rs), not the JSON.

### Reference documents

| File | Source | Versioned? |
|------|--------|------------|
| `tools/server.wsdl` | `https://voip.ms/api/v1/server.wsdl` (public) | Yes -- committed |
| `tools/scratch/VoIP.ms - Customer Portal_ API Documentation.html` | `https://voip.ms/m/apidocs.php` (requires login) | No -- gitignored |
| `tools/scratch/API.zip` | `https://voip.ms/api/v1/API.zip` (public) | No -- gitignored |

Only `server.wsdl` is committed. The scratch files are not version-controlled.

The HTML doc is the one input you can't script: `apidocs.php` is behind
Cloudflare and requires a logged-in browser session.

1. Log into the VoIP.ms customer portal in a browser.
2. Open `https://voip.ms/m/apidocs.php` and use the browser's "Save Page As →
   Web Page, Complete" to write
   `tools/scratch/VoIP.ms - Customer Portal_ API Documentation.html` (plus its
   `_files/` directory). `tools/scratch/` is gitignored, so nothing here is
   committed.

### Full refresh procedure

Run all of it whenever either input changes; the WSDL-only and HTML-only
shortcuts are just subsets.

```bash
# 1. Refresh the public inputs.
curl -o tools/server.wsdl https://voip.ms/api/v1/server.wsdl
#    (save the HTML doc manually as described above)

# 2. Re-extract the two generated tools/ JSON files from the HTML.
HTML="tools/scratch/VoIP.ms - Customer Portal_ API Documentation.html"
cargo xtask extract-responses "$HTML"
cargo xtask extract-statuses  "$HTML"

# 3. Review the extract diffs BEFORE regenerating (see checklist below).
git diff tools/api-responses.json tools/api-statuses.json

# 4. Audit the boolean-flag tables against the refreshed docs. Advisory:
#    a reported candidate is either a new flag (add it to FLAG_01_FIELDS /
#    FLAG_YES_NO_FIELDS in xtask/src/field_overrides.rs) or a two-valued
#    enum (declare it in the overrides JSON instead); a "stale" entry means
#    the docs dropped the field.
cargo xtask check-flags

# 4b. Audit the parameter names the docs list against the WSDL inputs, after
#     CORRECTIONS in xtask/src/wsdl.rs. A documented parameter the WSDL lacks
#     has no field, so no caller can set it. Each finding gets a CORRECTIONS
#     entry once a second source agrees with the docs (voip.ms's PHP client in
#     API.zip, or a live call), or goes in the command's DELIBERATE list with
#     the reason. Run it after a WSDL update too.
cargo xtask check-params

# 5. Apply any corrections to tools/api-response-overrides.json (NOT the
#    generated files), then regenerate src/generated.rs. Heed its warnings:
#    a parameter documented as base64 but absent from BASE64_FILE_PARAM_PATHS
#    in xtask/src/field_overrides.rs is a method that needs the multipart
#    transport (design decision #7) and will not work over GET.
cargo xtask gen

# 5b. Refresh the wire-method list the live harness compiles in. Its key-path
#     table comes out of `gen` above, from the same shapes, so the two cannot
#     describe different surfaces; `cargo xtask dump-fields` rebuilds it alone
#     if you need it.
cargo xtask dump-methods

# 5c. Audit the emitted surface for a field typed one way to read and another
#     to write, and for a params field ident typed two ways across methods. A
#     real finding gets a field-name entry in xtask/src/field_overrides.rs (or,
#     for a field holding a different set of values, its own ident in
#     FIELD_IDENT_OVERRIDE) and a regen; a pair meant to differ goes in the
#     command's DELIBERATE or DELIBERATE_PARAMS list with the reason. CI runs
#     this, check-flags and check-params with --deny, so a finding left here
#     fails the build.
cargo xtask check-types

# 6. Run the quality gate (see "Quality gate" below).

# 7. Review the generated diff, update CHANGELOG.md, and commit
#    tools/*.json + src/generated.rs together.
git diff src/generated.rs
```

A CHANGELOG entry that breaks the public API is marked **Breaking** and goes
under `### Changed`, even when it fixes a bug, so each release lists its
breaking changes in one section.

Both `cargo xtask gen` and `extract-*` print summary counts (methods covered,
status codes, method descriptions, methods missing output blocks). Compare
them against the previous run -- a sudden drop usually means the HTML layout
shifted and a scanner needs updating (see "Extractor internals").

### Review checklist

The extractors are regex/structure scanners over hand-authored HTML, so each
refresh needs eyes on the diff, not just a green build:

* **New WSDL methods** -- `cargo xtask gen` reports the method count. New
  methods get a `*Params`/`*Response`/`Client` method automatically. Confirm
  the snake_case and PascalCase names read correctly; a new acronym can
  produce a single-letter token (`getDIDsInfo` → `get_di_ds_info`). Fix by
  adding the acronym to the `ACRONYMS` const in
  [xtask/src/main.rs](xtask/src/main.rs) and regenerating. A new method also
  needs a home in the `livetest` harness: run `cargo xtask dump-methods` to
  refresh `livetest/src/wire_methods.rs` (`gen` already refreshed
  `livetest/src/response_fields.rs`), then assign the method to exactly one
  area's `methods()` in `livetest/src/areas/`. The completeness gate
  (`cargo test -p livetest`) fails until every wire method is owned by exactly
  one area.
* **A WSDL correction that no longer fits** -- every xtask command that parses
  the WSDL (`gen`, `extract-responses`, `check-flags`, `check-params`, `dump-fields`) fails
  when an entry in `CORRECTIONS` in [xtask/src/wsdl.rs](xtask/src/wsdl.rs)
  stops matching it. The message names the case:
  * "stale WSDL correction": the WSDL now declares the renamed-to or added
    parameter. Drop the entry.
  * "no longer declares": the parameter being renamed is gone. Confirm the
    server still reads the corrected name before dropping the entry.
  * "no ... to insert ... before": the anchor of an addition is gone, but the
    parameter is still missing. Anchor the entry on another field.
  * "no longer has this method": the method is gone. Drop the entry.
* **New base64 file parameters** -- a method taking one cannot work over GET
  (design decision #7). `cargo xtask gen` warns for any parameter whose mined
  description mentions base64 that is not in `BASE64_FILE_PARAM_PATHS` in
  [xtask/src/field_overrides.rs](xtask/src/field_overrides.rs). Confirm the
  parameter really carries a file, add its `"wireMethod.field"` path, and
  regenerate; `requires_multipart` then names the method, and `Client::call` /
  `call_raw` send it as a multipart POST. A stale
  entry (a parameter the WSDL dropped) fails the run outright.
* **New status codes** -- `api-statuses.json` grows; each new code becomes an
  `ApiStatus` variant. If two codes collapse to the same PascalCase variant,
  `cargo xtask gen` fails loudly with a "duplicate status variant" error --
  resolve by adjusting the acronym list or treating one as `Unknown`.
* **Mis-typed response scalars** -- a phone-number field parsed as `integer`,
  a `0/1` flag parsed as `integer`, a date placeholder, etc. Fix via a
  per-path retype in `api-response-overrides.json`, which also gives a
  `sample` of the value voip.ms sends: the docs' sample was written for the
  wrong type, and the shapes are read as JSON as well as rendered to Rust. A
  patch is worth keeping even when a field-name override fixes the Rust type,
  since its type and sample still correct the JSON. A patch that sets the type
  the extract already has fails `cargo xtask gen`: the docs have caught up, so
  delete it.
* **Mis-structured responses** -- the docs print a list as a single object
  (`getTerminationRates`'s `route`), or a map whose keys are data
  (`getLNPListStatus`'s `list_status`). Patches only retype scalars, so these
  take a full `shape` replacement for the method. A `map` also reads a JSON
  array as the map keyed `0` to `n - 1`, which is how PHP's `json_encode`
  writes one with exactly those keys: `getLocations` documents a list of names
  and sends one while the built-in location `0` is the only one, but sends
  `{"0": ..., "1713": ...}` once another exists. A doc sample that is a bare
  list of names is worth that check against an account with more than one
  entry. A map's keys are `String` unless
  `NUMBER_KEYED_STRING_MAP_RESPONSE_PATHS` in `xtask/src/field_overrides.rs`
  types them `u64` for a map keyed by a number (a record id, a speaker
  number). A PHP array that numbers its entries from anything but `0` is
  always an object on the wire: `getCallTranscriptions` numbers its
  `speakers` from 1, so the docs' list is `{"1": ..., "2": ...}`.
* **Undocumented status codes** -- a code the live API returns that the
  docs' Error Codes table omits goes in `undocumented_statuses`. If the docs
  later list it, `cargo xtask gen` fails until the entry is deleted.
* **Undocumented response fields** -- the extractor only sees what the Output
  block lists, so a field the API returns but the docs omit is invisible to it
  (`getCDR`'s `ip` and `useragent`, found by diffing a live response against
  the typed one). Declare it in the `additions` section of
  `api-response-overrides.json`. If the docs later pick the field up,
  `cargo xtask gen` fails with "already in the extracted shape" -- delete the
  now-stale addition.
* **Unparseable Output blocks** -- the extractor warns (`skipping output --
  parse error`). Two methods are known-unparseable and covered by full shape
  replacements in the overrides file (`setSIPURI` has no Output block;
  `getLNPDetails` uses a non-standard PHP dialect). A *newly* unparseable
  method needs the same treatment.
* **`doc` build failures** -- newly mined `param_docs`/`method_docs` text can
  contain bare URLs or `[bracketed]` prose that rustdoc rejects. The generator
  sanitizes these (`sanitize_doc_word` in `main.rs`: URLs → `<…>` autolinks,
  `[` / `]` → escaped), but a novel pattern can still slip through -- that's
  why the quality gate runs the strict `cargo doc`, as CI does. Extend
  `sanitize_doc_word` if it does.
* **Parameter notes and flag descriptions** -- `cargo xtask gen` warns when a
  method has a `param_notes` entry that no field renders (it takes no routing
  field and has no `param_docs` override), and when a `bool` param's
  description still spells a wire value (`1/0`, `'yes'`) after the generator
  drops the usual value notes. Both want a `"wireMethod.field"` entry in the
  `param_docs` section of `api-response-overrides.json` that says the same
  thing in the field's own terms: the note worked into the fields it is
  about, the flag described as `true` / `false`. Name another param by its
  Rust ident there, since that is the name a caller sees. An entry naming an
  undeclared param, or repeating the mined text, fails the run.
* **Field names** -- a new wire name that runs words together, spells an
  on/off switch other than `*_enabled`, or names a concept another field
  already names differently gets an entry in `FIELD_IDENT_RENAME` in
  [xtask/src/main.rs](xtask/src/main.rs) (design decision #5). An entry
  whose wire name no struct carries any more fails the run.
* **Merged parameter rows** -- when the source HTML lacks a clean line break
  between two parameters, the param-doc scanner can merge them
  (e.g. a description ending `…Todayclient => [Required] …`). These are
  cosmetic doc-comment artifacts; fix the source-faithful text only if it's
  egregious.

### Extractor internals

If a refresh shows a scanner has stopped finding content (counts drop sharply),
the HTML layout likely changed. The scanners in
[xtask/src/extract.rs](xtask/src/extract.rs) all key off specific CSS class
strings:

* method detail/title cells: `toptitlex normaltextbold`
* two-column rows (params, outputs, method descriptions, status codes):
  `leftmenubottomtdlinefull normaltext` / `leftmenubottomtdlinerightfull normaltext`
* the status table is anchored on the `Error Codes` title cell and stops at
  the next section title; method descriptions are filtered to known WSDL
  operation names so section headers and the error table are excluded.

Update the class-string constants if VoIP.ms reskins the docs.

## Quality gate

Run this before a commit and before pushing a release tag. It is every check
`rust-ci.yaml` runs, coverage aside, so a pass here means CI passes too.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features unchecked-raw -- -D warnings
cargo test --workspace --features unchecked-raw,serde_json/arbitrary_precision
cargo test --workspace --features unchecked-raw
cargo check --no-default-features --features native-tls
cargo xtask check-types --deny
cargo xtask check-flags --deny
cargo xtask check-params --deny
RUSTDOCFLAGS="-D warnings -D rustdoc::broken_intra_doc_links" \
  cargo doc --no-deps --workspace
cargo xtask gen
cargo xtask dump-methods
cargo check --workspace --all-targets --features unchecked-raw
git status --short
```

The last four lines regenerate the emitted surface and build it. CI fails on
any diff they leave (`git diff --exit-code`), so `git status` must show no
change to `src/generated.rs`, `tools/param-docs.json` or `livetest/src/` that
the commit does not include.

## Releasing

Publishing is automated via [.github/workflows/release.yaml](.github/workflows/release.yaml).

1. Ensure Cargo.toml has the target version, and that both `voip-ms` install
   snippets in README.md name the same `MAJOR.MINOR`.
2. Move release notes from Unreleased into a versioned section in CHANGELOG.md.
   **Insert a new heading above the newest existing one; never rename an
   existing heading in place.** Renaming files the outgoing release's notes
   under the new number and drops the previous version from the file entirely,
   which is how v0.12.0's notes went missing and had to be restored.
3. Point the version's link reference at its release tag. An unreleased
   version's entry compares against `HEAD`
   (`[0.13.0]: .../compare/v0.12.2...HEAD`); once the tag exists it becomes
   `[0.13.0]: .../releases/tag/v0.13.0`, like every entry below it. Left alone
   it keeps moving with `main` and stops naming the release.
4. Run the quality gate, push the release commit, and wait for `rust-ci.yaml`
   to pass on it. `release.yaml` stops before publishing when the gate fails,
   but the tag then has to be deleted and pushed again.
5. Push a tag in the form vX.Y.Z.

```bash
git tag v0.1.1
git push origin v0.1.1
```

On tag push, the workflow verifies the tag version matches Cargo.toml, runs
fmt/clippy/tests, performs cargo publish --dry-run, publishes to crates.io
using CRATES_IO_TOKEN, and creates a GitHub release.

## Testing strategy

The suite has two layers with different jobs.

1. **Behavioral tests** encode independent knowledge of the VoIP.ms wire
	 contract, so they hold regardless of how `generated.rs` is produced:
	 * `tests/client.rs` (`wiremock`) asserts a success response surfaces the
		 full envelope verbatim; a non-success status maps to `Error::Api`; a 5xx
		 to `Error::Http`; a missing `status` field to `Error::InvalidResponse`;
		 `None` fields are omitted from the query; and typed deserialization via
		 `call`/`call_raw` works. It also pins specific documented wire
		 forms (routing tags, `1`/`0` and `yes`/`no` flags, `-1`/`0000-00-00`
		 sentinels, enum codes) and the per-method transport split: the four
		 methods with a base64 file parameter POST multipart with nothing in the
		 URL, every other method stays a GET, and a value's wire form is the same
		 either way.
	 * Unit tests in `src/responses.rs` cover every custom (de)serializer,
		 including the malformed-input error paths.

2. **Codegen-drift oracles** (`tests/generated_*.rs`) are a fixed,
	 hand-maintained check on the generated surface. `src/generated.rs` is
	 produced by `cargo xtask gen`; these tests are authored *independently* of
	 it, so they catch a generator that drops, renames, or mistypes a type:
	 * `generated_params.rs` -- all 222 `*Params` serialize to a JSON object.
	 * `generated_responses.rs` -- all 333 `*Response` structs deserialize from
		 a bare `{}` (every field is optional/defaulted).
	 * `generated_enums.rs` -- each wire enum's `from_wire`/`as_wire`/`Display`/
		 serde round-trip and `Unknown` fallback.
	 * `generated_api_status.rs` -- every `ApiStatus` code, documented or only
		 seen live, transcribed by hand, round-trips and is classified as
		 documented.

	 These are deliberately NOT generated by `xtask`: sharing the codegen's
	 inputs would give them the codegen's blind spots. After a
	 [regeneration](#regenerating-the-api-surface), if the type/enum/status set
	 changed, a compile or assertion failure here is the gate working -- update
	 the affected oracle by hand to match the new intended surface, do not
	 suppress it.

3. Live calls to VoIP.ms are intentionally excluded from CI because they
	 require real credentials and account state.

## Live API verification (`livetest`)

The `livetest` workspace member is an operator-local harness that exercises the
API against a real account to catch response-shape drift the wiremock tests
cannot -- the recurring class of bug where the live API returns JSON the
generated `*Response` type can't deserialize. Its central check fetches each
method's raw envelope, then attempts the typed deserialization over it, so a
failure is unambiguously drift (raw succeeds, typed fails) rather than a network
or API error, and it prints the raw JSON alongside the serde error, ready to
paste into a `tools/api-response-overrides.json` fix.

It is a `[[bin]]` member (`publish = false`), so it never ships in the published
crate and never runs under `cargo test`. Invoke it explicitly:

```bash
cargo run -p livetest -- [OPTIONS]
cargo run -p livetest -- --list-areas   # enumerate areas; no credentials needed
cargo run -p livetest -- --help
```

### Selection: areas x depth

Two orthogonal dimensions choose what runs:

* **Areas** (`--areas dids,sms,...`, `--all-areas`, `--exclude ...`) -- the 222
  methods partition into functional areas (dids, sms, mms, voicemail, cdr,
  account, subaccount, fax, forwarding, e911, conference, ivr, queue,
  phonebook, porting, reseller, callflow, reference). The default set is every
  *free* area; the costly-by-nature areas (`account`, `e911`, `fax`, `porting`,
  `reseller`) are excluded until named, so they run only "once in a while."
* **Depth** (`--depth probe|lifecycle|costly`, default `probe`):
  * `probe` -- read-only calls only, with the raw-vs-typed drift diff. Free.
  * `lifecycle` -- also runs free create -> read -> delete fixtures. The
    `callflow` area's recording fixture is the only one that uploads a file:
    it generates a two-second 8 kHz WAV, creates a recording from it, reads the
    stored file back, and deletes it. That payload is several times the request
    line a GET fits, so it is the only live exercise of the multipart transport
    (design decision #7). VoIP.ms re-encodes what it stores, so the read-back
    reads the stored file's duration out of its WAV header and compares that to
    the seconds uploaded. Neither byte equality nor a byte floor would do: a
    re-encode to a narrower codec halves the size while losing no audio.
  * `costly` -- also runs money/irreversible methods. Requires
    `--i-understand-this-costs-money`. Each costly method fires only when its
    own input (e.g. `--order-test-did`, `--sms-dst`, `--payment-amount`) is
    supplied; without it the method is skipped, not failed.

A pre-flight sweep reconciles leftover fixtures from prior runs (matched by an
ownership marker, plus a git-ignored run-ledger for un-markable resources like
DIDs) before creating any new ones, and aborts if it cannot reach a clean slate.

### Connecting through an API server

By default the harness targets the real VoIP.ms API server, which requires the
caller's source IP to be on the account's API allow-list. To run from a
non-allow-listed host, point it at an allow-listed API server (a reverse proxy
that forwards to VoIP.ms from an allow-listed IP) and, if that server gates
access, supply its add-on HTTP Basic auth (separate from the VoIP.ms API
credentials):

* `--api-url` / `LIVETEST_API_URL` -- the server's REST endpoint.
* `--api-basic-username` / `LIVETEST_API_BASIC_USERNAME`
* `--api-basic-password` / `LIVETEST_API_BASIC_PASSWORD`

### Secrets

All secrets are supplied at runtime, never committed:

* `--username` / `VOIP_MS_USERNAME`, `--password` / `VOIP_MS_PASSWORD` -- the
  VoIP.ms API credentials (username is the account email; the password is the
  distinct API password from the portal's SOAP & REST/JSON API page).
* the API-server URL and Basic-auth pair above, if used.
* fixture inputs (destination numbers, DIDs, amounts) passed per run.

Credentials and the API-server auth are redacted from all harness output, and
the run-ledger (`livetest-ledger.jsonl`, which may contain DIDs/usernames) is
git-ignored. Keep any local env file out of the repo.

### Example

A read-only drift sweep across every area (free and costly-by-nature), through
an allow-listed API server, with all secrets from the environment:

```bash
VOIP_MS_USERNAME=... VOIP_MS_PASSWORD=... \
LIVETEST_API_URL=https://your-api-server.example/api/v1/rest.php \
LIVETEST_API_BASIC_USERNAME=... LIVETEST_API_BASIC_PASSWORD=... \
cargo run -p livetest -- --all-areas
```

The run prints per-method `pass` / `fail` / `skip` / `drift` / `unmodeled` lines
and a final JSON summary; it exits non-zero if anything failed, drifted, or came
back unmodeled.

### What the harness checks, in both directions

Each probed method is checked twice against the same raw envelope:

* **drift** -- the typed `*Response` could not deserialize what arrived. The
  crate is broken for that method until an override fixes the shape.
* **unmodeled** -- the response carried keys no `*Response` field claims, so the
  typed surface dropped them. This needs its own check precisely because it
  cannot fail a deserialization: the generated structs carry no
  `deny_unknown_fields`, which is what keeps a VoIP.ms addition from breaking
  every caller. `getCDR`'s `ip` and `useragent` were dropped this way from the
  first release until someone diffed a raw response by hand.

An `unmodeled` line prints the `additions` entry to paste into
`tools/api-response-overrides.json`, so the finding is also the fix. Only a
*populated* response can show per-record fields -- a method the account has no
data for passes trivially, which is why breadth of account data matters more
here than breadth of methods.

### CI

Not wired to CI yet. GitHub-hosted runners use ephemeral egress IPs that the
VoIP.ms per-account allow-list rejects (`ip_not_enabled`), so a future CI job
must run from an allow-listed host or through an allow-listed API server, with
the credentials and server auth held as secrets.

## CI/CD workflows

* `rust-ci.yaml` runs on pull requests and pushes to `main`:
	* `cargo fmt --all -- --check`
	* `cargo clippy --workspace --all-targets --features unchecked-raw -- -D warnings`
	* `cargo check --no-default-features --features native-tls` -- the only
		build of the non-default TLS backend, kept out of the test job because
		reqwest picks native-tls when both stacks are on
	* `cargo test --workspace --features unchecked-raw` with coverage
		instrumentation. `--workspace` matters: the root package is also the
		workspace root, so a bare `cargo test` silently skips livetest and xtask.
		It also puts livetest in the coverage denominator, where most of it
		cannot execute without the live API
	* coverage summary posted to pull requests via
		`ecliptical/covdir-report-action`
	* `cargo xtask check-types --deny`, `check-flags --deny` and
		`check-params --deny`
	* `cargo xtask gen && cargo xtask dump-methods`, then a build and
		`git diff --exit-code`. Nothing else regenerates, so without this a
		generator change that altered the emitted surface reaches `main` and is
		found by whoever next runs `gen`, as a diff they did not make. Compiling
		what the run just wrote is also the only gate that reads inside an
		emitted macro body, which neither `syn` nor `rustfmt` parses
* `dependabot-automerge.yaml` auto-approves and auto-merges safe Cargo
	updates from Dependabot.
* `release.yaml` runs on `v*` tags:
	* validates tag version against Cargo.toml
	* runs the same gate as `rust-ci.yaml`, plus a publish dry run. Keep the
		two in step: a tag build that is weaker than the PR gate publishes what
		the PR gate would have caught
	* publishes to crates.io with `CRATES_IO_TOKEN`
	* creates a GitHub release from the tag

Live verification is not a CI workflow; it is the operator-local `livetest`
harness described under "Live API verification (`livetest`)" above.
