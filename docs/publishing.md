# Publishing to crates.io

Nothing here has been run. Nothing is published, `publish = false` is set in `fatkit/Cargo.toml` and in
`fatkit-cli/Cargo.toml` exactly where it was, no tag has been pushed, and the owner has not made the decision to publish.
This page prepares the setup so that a release is a tag push. The pattern is the one in `rdpkit`'s `docs/publishing.md`
(its local branch), adapted for a workspace of two publishable crates.

Source for the Trusted Publishing facts: the crates.io page <https://crates.io/docs/trusted-publishing> as summarised
in `rdpkit`'s page (read 2026-12-05); this session did not re-read it. Re-read it before relying on a detail, since
crates.io changes.

## What publishes, and what never does

| Member | Published? | Why |
|---|---|---|
| `fatkit` (root) | yes, first | the library: `no_std`, no dependencies, no `unsafe` |
| `fatkit-cli` | yes, second | the tool; depends on `fatkit` by path today |
| `fatkit-allocprobe` | **never** | holds the only `unsafe` in the repository (a counting global allocator) and exists to test the library; it stays `publish = false` permanently and is not a member of the workspace, so the release workflow cannot reach it |

## What `cargo package` ships (checked 2026-12-05)

Both manifests carry an `include` allow-list (so nothing new ships by accident), not an exclude list. `cargo package -p
fatkit` was run locally on a clean tree (it uploads nothing; `cargo publish --dry-run` refuses a `publish = false` crate,
so it is not the check) and the packaged crate **verifies** (it builds from its own tarball).

- **`fatkit` ships (55 files):** `src/`, `tests/` (including the env-gated tests, which skip without their environment
  variables), `docs/layout.md`, `msrv.md`, `sources.md`, `publishing.md`, `tools/make_fixtures.ps1` and
  `tools/populate.py` (the generator of the test volumes, not its output), `README.md` (the crate documentation),
  `CHANGELOG.md`, `ROADMAP.md`, `PLAN.md`, `CONTRIBUTING.md`, `LICENSE`, the lint and toolchain files, `Cargo.toml`,
  `Cargo.lock`.
- **Does not ship:** agent instructions (`AGENTS.md`), CI workflows (`.github/`), any volume image or capture, the
  Docker fixture output (it is written outside the repository), `.claude/`, anything from `D:\hyperv`, the nested
  `fatkit-cli/` and `fatkit-allocprobe/` packages.
- **Specification text.** The Microsoft FAT specification and its extract are never in the repository and do not ship.
  `docs/sources.md` ships: it holds field names, offsets and numbers read from the specification and our own wording,
  with a few quoted phrases of under a dozen words each, and it names the document. A search of the packaged files for
  the agreement's and the document's own text found only that title. Whether to keep `docs/sources.md` in the package
  is a judgment for the owner: it is the audit trail for every constant, but the licence question for the specification
  (`ROADMAP.md`, D-F1) is open, and removing it from `include` is a one-line change.
- `tests/real_volume.rs` and `tests/common/real.rs` ship: they name no image and carry no volume content.
- **`fatkit-cli` ships (10 files):** `src/`, `tests/cli.rs`, `README.md`, `Cargo.toml`, `Cargo.lock`.

## The CLI cannot verify yet

`fatkit-cli` depends on `fatkit = { version = "0.1.0", path = ".." }`: the version is in place beside the path, as
publishing needs. `cargo package -p fatkit-cli` resolves that dependency from crates.io, where `fatkit` does not exist
until the library is published, so it fails to verify (the exact error, 2026-12-05: `no matching package named \`fatkit\` found, location searched: crates.io index`); only its file list can be checked now, and it is clean. After
the library's first publish, `cargo package -p fatkit-cli` is the check.

## What must change before the first real publish (not changed yet)

1. **Remove `publish = false`** from `fatkit/Cargo.toml` and `fatkit-cli/Cargo.toml` only when the owner says to publish.
2. **Versions move together.** The workflow refuses a tag unless it equals both crates' `version`, and the `fatkit`
   version in `fatkit-cli`'s dependency must be bumped with them.
3. **Dev-only path dependencies.** None: the tests of both crates use no other crate. (`fatkit-allocprobe` depends on
   `fatkit` by path, but it never publishes.)

## One-time setup, in order (the owner, not an agent)

1. Check the names are still free on crates.io: `fatkit` and `fatkit-cli`. `PLAN.md` records `fatkit` free on 2026-12-04;
   names are first come.
2. Publish `fatkit` 0.1.0 once with an API token (`cargo login`, then `cargo publish -p fatkit`), made by the owner,
   used from a terminal and never stored in a repository or given to an agent. Trusted Publishing needs the crate to
   exist first. Then `fatkit-cli` the same way.
3. On crates.io, for **each** of the two crates: Settings, Trusted Publishing, Add, GitHub: repository owner
   `b1tninja-labs`, repository `fatkit`, workflow filename `release.yml`, environment `release`.
4. On GitHub: Settings, Environments, New environment named `release`, with required reviewers and a tag rule. This is
   the human gate before any release.
5. Revoke the first API token on crates.io once Trusted Publishing works.

## A release

Bump `version` in both manifests (and the `fatkit` version in `fatkit-cli`'s dependency), commit, tag `v<version>` and
push the tag. `.github/workflows/release.yml` checks the tag against both versions, runs the same checks as `ci`, runs
`cargo package --list` for both crates, waits for the `release` environment approval, takes a short-lived token from
`rust-lang/crates-io-auth-action` and runs `cargo publish -p fatkit`, then `cargo publish -p fatkit-cli`. A published
version cannot be deleted from crates.io, only yanked, so the listing and the approval are the safety.

## Pinned actions

`release.yml` pins each action to the commit `rdpkit`'s workflow uses (`actions/checkout` v6,
`dtolnay/rust-toolchain` stable, `rust-lang/crates-io-auth-action` v1.0.6). Those pins were **copied, not re-looked-up**
by this session. `ci.yml` still uses floating tags; pin them the same way when it is next edited.

## What could not be verified here

- That the pinned commits are the ones the tags name (no GitHub API call was made).
- That crates.io accepts the manifests (no upload is attempted by design); `cargo package` accepted the library.
- That `cargo package -p fatkit-cli` passes: it cannot until the dependency has a version and the library is on
  crates.io. `cargo package --list -p fatkit-cli` works and is what the workflow runs.
- The `release` environment, the trusted-publisher entries and the first publish do not exist yet.
