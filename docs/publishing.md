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

## What `cargo package --list` ships (checked 2026-12-05)

`cargo package -p fatkit` was run locally (it uploads nothing; `cargo publish --dry-run` refuses a `publish = false`
crate, so it is not the check): 57 files, 295 KiB, 87 KiB compressed, and the packaged crate builds.

- **Ships:** `src/` and `tests/` (including the env-gated tests, which skip without their environment variables),
  `docs/` (`layout.md`, `msrv.md`, `sources.md`), `tools/make_fixtures.ps1` and `tools/populate.py` (the generator of
  the test volumes, not its output), `README.md` (the crate documentation), `CHANGELOG.md`, `ROADMAP.md`, `PLAN.md`,
  `AGENTS.md`, `CONTRIBUTING.md`, `LICENSE`, the lint and toolchain files, `Cargo.toml`, `Cargo.lock`.
- **Does not ship:** any `.img`, `.vhd`, `.vhdx`, `.iso` or `.bin` file (`exclude` in both manifests and `.gitignore`);
  the Docker fixture output (it is written outside the repository); `.claude/` and `.github/`; the nested
  `fatkit-cli/` and `fatkit-allocprobe/` packages (each packages itself); anything from `D:\hyperv`.
- **Specification text.** The Microsoft FAT specification and its extract are never in the repository and do not ship.
  `docs/sources.md` ships: it holds field names, offsets and numbers read from the specification and our own wording,
  with a few quoted phrases of under a dozen words each, and it names the document. A search of the packaged files for
  the agreement's and the document's own text found only that title. Whether to keep `docs/sources.md` in the package
  is a judgment for the owner: it is the audit trail for every constant, but the licence question for the specification
  (`ROADMAP.md`, D-F1) is open, and `exclude = ["docs/sources.md"]` is a one-line change.
- `tests/real_volume.rs` and `tests/common/real.rs` ship: they name no image and carry no volume content.
- `fatkit-cli`'s package: `src/`, `tests/cli.rs`, `README.md`, `Cargo.toml`, `Cargo.lock`.

## What must change before the first real publish (not changed yet)

1. **Path dependency to version dependency.** `fatkit-cli/Cargo.toml` has `fatkit = { path = ".." }`. A published crate
   needs `fatkit = { version = "0.1.0", path = ".." }` (cargo uses the version on crates.io and the path locally),
   and the library must be published first. `cargo package --list` does not notice this; `cargo package` and
   `cargo publish` do.
2. **Remove `publish = false`** from `fatkit/Cargo.toml` and `fatkit-cli/Cargo.toml` only when the owner says to publish.
3. **Versions move together.** The workflow refuses a tag unless it equals both crates' `version`.
4. **Dev-only path dependencies.** None: the tests of both crates use no other crate. (`fatkit-allocprobe` depends on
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
