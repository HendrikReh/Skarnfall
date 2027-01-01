# Contributing to Skarnfall

Read the [engineering guide](docs/README.md) for the architecture and [README](README.md) for the Mac build. The Rust build uses the checked-in assets. Blender, speech tools and FFmpeg are optional for asset authors.

## Start a change

Use `bd prime`, `bd ready` and `bd show <id>` to check the local task and its acceptance criteria. Claim it with `bd update <id> --claim`. Create a dedicated branch and worktree for concurrent work. Use one checkout per agent. Keep service and build output isolated.

For a new defect, reproduce it with the narrowest test that exercises the failing boundary. A bug involving deferred ECS commands needs the actual system schedule. Capture the failure, fix it, then run related scenarios and the wider checks.

## Local verification

Install **just** for the shortcuts or use the underlying commands directly.

```sh
just setup
just check-local
just test-local
just clippy-local
just validate
```

`just verify` runs the automated local gates. Both feature configurations use the release profile. The package omits the developer feature. Run `just test-player` to test that configuration separately. Use `cargo test --locked --release -p skarnfall-core` to focus on the rules. Run `just test-packages` after changing a manifest or moving code between the [packages](docs/architecture/overview.md). In agent worktrees prefer the local recipes. Each scopes Cargo output to this checkout.

Run `just properties-local` for generated checks. Use `just coverage-local` for a fresh subsystem report. See [property testing and line coverage](docs/development/coverage.md) for seed replay, LLVM setup and coverage scope.

Run `just reference` to build the searchable [engineering reference](docs/development/reference.md). Run `just test-reference` and `just check-reference` when changing its inputs or builder.

The [release checks](docs/operations/releases.md) include a local snapshot for changes awaiting review. When changing a runtime asset, follow the [asset manifest procedure](docs/content/authoring.md). Keep generated notices, local archives and raw build logs under ignored output directories.

## Conventions

Keep rules in `crates/core` and everything that shows, plays, saves or reads input in the game. Keep gameplay in simulation time and speaker pacing in real time. UI, accessibility and bot requests use the same validated actions. Never use a translated label or a transient ECS entity as a persistent identifier. Treat errors at storage and content boundaries as recoverable. Keep project Rust safe and lint exceptions local with an explanation.

Format new Rust modules with rustfmt. Existing files use a compact style. Keep whole-file formatting changes separate from fixes. Explain lasting trade-offs in a [decision record](docs/decisions/README.md). Change tests, relevant reference tables and end-user instructions together.

## Review and handoff

Inspect the diff including untracked files. Summarize the observable change, tests, visual evidence when relevant and any unverified platforms. Keep one coherent purpose per review. Use Beads for follow-up and close work once its acceptance criteria are verified.

Keep local databases, screenshots from experiments, machine paths, model weights, signing material and build output outside version control. The public Beads snapshot is curated separately. Never auto-export over it or sync the private database. The owner controls publication, release credentials and approved Git operations.
