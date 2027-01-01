# Preparing a Mac release

The [release target](../decisions/0004-distribution.md#release-target) is the local M4 Pro with 64 GiB of memory. Verify the build, [replay fixtures](../development/replay.md#local-fixture-suite), performance and installation on this Mac. A second Mac is optional.

## Decide what is compatible

Use patch releases for compatible maintenance, minor releases for gameplay changes before 1.0, and a release candidate suffix during validation. Keep package version, release notes and UI consistent. Profile, settings, checkpoint, simulation, generator, replay and content versions advance independently when their contracts change.

## Rehearse a working copy

Run `just snapshot` for a local rehearsal before changes are committed. This writes `dist/Skarnfall-snapshot.zip` and prints its checksum. It includes eligible untracked source files. Review the file list and keep the result private. Extract into a fresh directory, even if a previous build passed.

```sh
just snapshot
unzip -Z1 dist/Skarnfall-snapshot.zip
mkdir -p target
stage=$(mktemp -d "$PWD/target/rehearsal.XXXXXXXX")
unzip -q dist/Skarnfall-snapshot.zip -d "$stage"
(
    cd "$stage" || exit 1
    just validate && just test-player && just package && just archive-local
)
```

The [source selection](../../tools/release.py) includes the Cargo files, licence, release notes, project documentation, runtime assets, source, pages, fixtures and build tools. The packages under `crates` contribute Rust sources and manifests. It omits agent configuration, Git and Beads data, credentials directories and build output. It scans for known private path prefixes, the old project name, private key markers and email addresses in selected text formats. Inspect media metadata and any unfamiliar files manually.

## Verify the candidate

Start in a clean checkout of the intended revision. Record the Git revision, toolchain, hardware and tested macOS versions. Use Python 3.9 or newer, just and cargo-audit. The audit job uses `cargo install cargo-audit --version 0.22.1 --locked`.

```sh
git status --short --branch
just release-check
unzip -Z1 dist/Skarnfall-source.zip
unzip -Z1 dist/Skarnfall-local.zip
```

The release recipe runs the development gates, player-only tests, a lockfile audit, packaging and local archives. The source archive requires a clean checkout, including untracked files. Run it separately with `python3 tools/release.py source`. Each ZIP is reopened and checked against the selected paths, file modes and exact bytes. Save the SHA-256 printed for each archive alongside the revision. ZIP timestamps can differ between machines.

Review each finding from `just audit`. Use `cargo tree --locked --no-default-features --target aarch64-apple-darwin -i CRATE` to investigate whether the Apple silicon graph includes the affected crate. CI checks the whole lockfile. A cached offline database is useful for diagnosis but can miss new findings.

## Inspect the signed app

[Packaging](../../tools/package.sh) rebuilds the player without developer features. It remaps build paths and copies only [reviewed assets](../content/authoring.md). Run `just verify-package` to repeat checks for the bundle identity and version, Apple silicon executable, signature, private paths, developer controls, credits, licence, third-party inventory, asset bytes and exact file set.

The package check requires the declared macOS 13.0 minimum and reads the executable’s deployment target with `xcrun vtool -show-build`. A target newer than the bundle minimum fails verification. The SDK version can be newer. This check covers the binary metadata only. Use the [single-Mac frame test](../development/testing.md#measure-one-mac) alongside a launch test on the release Mac. Leave older macOS versions unverified unless tested separately.

Extract the local ZIP and verify the installed layout as well.

```sh
check=$(mktemp -d)
unzip -q dist/Skarnfall-local.zip -d "$check"
codesign --verify --deep --strict "$check/Skarnfall.app"
```

Launch from outside the source tree. Verify first launch, historical progress, a restart, end screens, voices, captions and the three maps. Use a disposable account for recovery tests. The bundle minimum is a packaging declaration. Report tested systems separately.

## Check third-party notices before distribution

Run `just check-notices` on the signed app. It verifies the complete reviewed inventory in `Contents/Resources/THIRD-PARTY.txt` against the locked Apple silicon graph offline. A local package can carry an unreviewed change. The release recipe and manual packaging workflow reject missing notices or a changed inventory. See the [notice review](notices.md) for the sources, recording evidence and update procedure.

Local ad hoc signing does not confer Developer ID distribution or notarization. Public binary distribution needs credentials, licence review, a signed archive, notarization, checksums and installation evidence from the release Mac.

## Release decision

Hold for failing tests, applicable unresolved high-severity security findings, crashes, data loss, broken migrations, invalid content, wrong victory or known deterministic divergence. Investigate performance, balance and visual regressions. Document accepted exceptions and their local Beads references.

Review [the changelog](../../CHANGELOG.md), install steps, guide and support text. Obtain the owner's explicit authorization for commits, tags, pushes, external signing submissions and publication. Keep the source release available independently of binary readiness.
