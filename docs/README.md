# Skarnfall engineering guide

Start with the [architecture](architecture/overview.md) for a tour of the running game. The [decision records](decisions/README.md) explain the intended design. They distinguish adopted policies from features a player can use today.

## Find a guide

| If you want to… | Read |
| --- | --- |
| Build, test or submit a change | [Contributing](../CONTRIBUTING.md) |
| Trace a battle or diagnose a wrong result | [Simulation and combat](architecture/simulation.md) |
| Recover progress or change a save format | [Persistence](architecture/persistence.md) |
| Change a tower, creature, map, model or line | [Content authoring](content/authoring.md) |
| Write interface text and announcements | [Voice and terminology](content/style.md) |
| Reproduce generated failures and inspect coverage | [Property testing and line coverage](development/coverage.md) |
| Record and compare battles | [Replay verification](development/replay.md) |
| Check button names, focus, motion and keyboard support | [Accessibility and controls](development/accessibility.md) |
| Measure performance and difficulty | [Testing and profiling](development/testing.md) |
| Build and search these docs offline | [Engineering reference](development/reference.md) |
| Prepare a Mac release | [Release procedure](operations/releases.md) |
| Review dependency notices and speech provenance | [Mac player notices](operations/notices.md) |
| Understand the offline boundary | [Security and privacy](../SECURITY.md) |

## Release plan

Release acceptance uses the local Apple M4 Pro with 64 GiB of memory, currently on macOS 27.3. Tests on other Macs are optional. See the [release procedure](operations/releases.md) for what to verify on this machine.

Use local Beads for work status and dependencies. The release plan below describes product scope. An entry here makes no claim that a build has shipped.

| Milestone | What a player should be able to do | Evidence for moving on |
| --- | --- | --- |
| 0.4 | Keep marks and endless records, hear announcements, play the three revised maps | Regressions fixed, save fixtures pass, combat repeatable, all nine balance cases measured, owner plays each Regular map and checks Veteran viability |
| Architecture Foundation | Keep playing the same three maps during the migration | Compare a common action trace in game and in the renderer-free runner before generation begins |
| 0.5 | Unlock Off the Map by holding Ochre Flats, preview or reroll a map, share a code, play 15 waves and continue, resume one run | Bounded generation, shared validation, recovery and performance evidence. A signed download has separate prerequisites |
| 0.6 | Choose orders, earn options through feats, replay an offline daily challenge | Identical shared offers across profiles, recoverable first attempt, later attempts count as practice |
| 0.7 | Play The Fen, The Ashfields and Outpost 6 on generated maps | Exercise the entire pipeline with The Fen first. Compare all three for tactical variety and cost |
| 1.0 | Install a signed build, play six landscapes with reliable saves | Measured performance on the local Mac, clean install, migration, replay and release checks |

The game stays offline and single-player. New options come through play. A campaign power ladder, accounts, telemetry, online leaderboards, executable plugins, additional player platforms and a full editor are outside 1.0.

## How to change the design

Explain lasting decisions in an ADR. Keep exact commands with the operation they perform. When a rule changes, update the player guide, regression scenario and affected ADR in the same change. A later decision should say which earlier assumption changed and why.
