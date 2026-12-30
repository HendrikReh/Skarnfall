# 0002 · Typed content and one runtime map

**Accepted.** Static Rust tables are easy to inspect, but a generated road network needs runtime ownership. Duplicating the map pipeline would give the bot and the game different validation rules.

Load typed RON definitions into a validated registry. Implement behaviours in Rust. Compose weapon patterns, creature capabilities, targeting, status effects and bounded modifiers. Reuse an owned map definition and one validator for authored roads, seeded maps and future restricted imports. Defer user scripting, arbitrary assets and editor development.

Keep the authored maps as the introductory experience. Generated games alone receive sandstorms, ice and crystal bonuses. Orders and feats belong to Off the Map. A personal game draws from earned options. Shared games use a common temporary order pool, so local unlocks cannot change the challenge. Generated layouts must terminate within a bounded number of attempts with a deterministic fallback.

**Trade-off.** Validation and schema maintenance cost more than editing constants. Move one family at a time, prove equivalence and use The Fen to evaluate the extension boundary before adding two more landscapes. Revisit only when a specific mechanic cannot be described cleanly.
