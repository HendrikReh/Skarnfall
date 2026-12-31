# 0004 · Local play and deliberate publication

**Accepted.** A self-contained Mac game can support reproducible challenges without an account or server. Enforce the [offline boundary](../../SECURITY.md) and validate shared data locally. Keep exports voluntary. Personal records can be edited. The game makes no competitive integrity claims.

Apple silicon macOS is the player platform. Keep headless verification portable. Maintain source builds and aim for a signed, notarized Mac download when credentials, hardware checks and redistribution review permit. Separate developer controls from the eventual player package. The owner authorizes external publication.

**Trade-off.** The team must support local recovery, versioned challenges and manual hardware checks. A telemetry service would simplify field diagnostics at the cost of the privacy commitment. Use opt-in reports with reviewed content instead. Reconsider additional platforms only with explicit support and testing capacity.

## Release target

**Accepted, 31 December 2026.** The owner plays on one Mac, so release checks focus on that configuration. Verify [simulation agreement](0001-simulation.md), performance and installation on the local M4 Pro. Comparisons with other machines are optional. Any support claim for another configuration needs its own evidence.
