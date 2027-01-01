# Security and privacy

Skarnfall plays offline on Apple silicon Macs. The game has no account, telemetry, automatic crash upload or update checks. Building from source uses Cargo to fetch dependencies. The website and repository are separate from the installed game.

**Bug reports.** About copies the game version, operating system version and graphics information at the player's request. Review the text before sharing it. Avoid attaching a full home directory, private paths, credentials or entire save history to a public issue.

**Local data.** Progress and preferences are editable. Treat saved values as untrusted. Each JSON document is bounded to 1 MiB. Preserve unknown versions. Restore a damaged primary only from a valid backup and keep the damaged bytes. See [recovery](docs/architecture/persistence.md). Personal results have no competitive integrity guarantee.

**Development.** Run the capture tools with trusted environment settings in a dedicated checkout. Leave `SKARN_SAVE` unset for ordinary bot runs. With `SKARN_SAVE=1`, captures use a separate `target/skarnfall-profile` under the working directory. Use a private scratch directory. The Mac package excludes the developer feature. Keep temporary screenshots and local databases private. Review dependency and asset changes before release.

**Replay evidence.** Only a developer build of the game and the separate simulator accept a replay. Neither is part of the Mac package. Playback reads at most 512 KiB plus one overflow byte from standard input. Actions refer to local cells and enumerated content. No tape provides a filename or command to execute. Traces can reveal a player's strategy. Record or share them deliberately. Keep raw logs private until reviewed.

**Release checks.** CI runs a RustSec audit against Cargo.lock and verifies the reviewed [asset manifest](tools/assets.sha256). Packaging remaps local Rust source paths and scans the executable and bundle resources. The [release checks](docs/operations/releases.md) inspect archive contents and flag missing dependency notices. Review the actual artifacts before sharing them. These checks cover known patterns and cannot detect every form of private information.

**Future imports.** Codes and shared maps must have bounded size, a known version and valid identifiers. Reject executable data, network references and filesystem paths. Enforce generation and geometry limits before allocating a level. Read the clipboard only after an explicit player action.

**Reporting a concern.** Contact the maintainer privately through an available repository security contact. If no private channel is listed, request one without posting sensitive details. Include the affected version, platform and observed impact. Preserve the smallest safe reproduction.
