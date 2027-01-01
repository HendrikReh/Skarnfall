# Reviewing the Mac player notices

The [release procedure](releases.md) checks the signed app’s `Contents/Resources/THIRD-PARTY.txt`. The current Apple silicon review covers 415 locked crate versions, including build tools and excluding test-only dependencies. It covers more than the code that survives linking. It does not cover a different platform or feature set.

## What the app carries

The [inventory builder](../../tools/notices.py) preserves the package version, Cargo licence expression, crates.io link and notice paths. Identical texts appear once with numbered references. Each upstream supplement has its own source link. Keep this inventory, the project [licence and required notice](../../LICENSE.md) and the credits together in the signed app.

The [review catalogue](../../tools/upstream/review.json) maps the 46 crate versions missing top-level texts to 22 published revisions across 13 repositories. Two further records cover the Bevy default font and MikkTSpace. The catalogue pins 27 distinct local files by SHA-256. For a relative path, follow the repository at the listed revision and path. Absolute links identify additional sources. The app contains the texts, so reading them needs no network.

| Case | Review decision |
| --- | --- |
| Alternatives and combined terms | Keep available alternatives and all components of combined expressions. Preserve the MIT grant and notices, Apache terms and applicable acknowledgements, BSD and ISC disclaimers, Unicode terms and Zlib origin statements. See [MIT](https://opensource.org/license/mit) and [Apache section 4](https://www.apache.org/licenses/LICENSE-2.0#redistribution). |
| Crates without a standalone upstream licence | Keep the original manifests for [dispatch](../../tools/upstream/rust-dispatch-Cargo.toml.txt) and [constgebra](../../tools/upstream/constgebra-Cargo.toml.txt). Retain Steven Sheldon’s authorship and the standard MIT grant for dispatch. Use the Apache-2.0 option for constgebra. No copyright year was inferred. |
| Additional acknowledgements | Keep the AccessKit authors and Chromium licence, Bevy credits, WESL copyright, cfg_aliases notices, dpi’s libm terms, unicode-ident’s Unicode licence and nested notices. Retain the SIL Open Font License texts for Fira Mono, Fira Sans and Noto Sans Symbols 2, and [Morten Mikkelsen’s Zlib notice](../../tools/upstream/MikkTSpace-Zlib.txt). |
| Apple bindings | Preserve the [objc2 licensing note](../../tools/upstream/objc2-LICENSE.md.txt), prior [MIT notice](../../tools/upstream/objc2-LICENSE.txt) and maintainer attribution. Upstream discusses SDK-derived bindings. The app distributes a compiled player without SDK headers or binding sources. Check the actual release toolchain against the [Xcode agreement](https://www.apple.com/legal/sla/docs/xcode.pdf) including section 2.4 before publication. |
| Standard library | Cargo metadata omits the standard library. The reference build used [Rust 1.100.1](https://github.com/rust-lang/rust/tree/20ddd01716a87c0fcf06ae4752d85a4abc15bcdf/library). Its installed `COPYRIGHT-library.html` lists Rust contributors, backtrace, Crossbeam and Unicode. The Fuchsia-only mutex is outside the macOS target. Recheck the toolchain’s notices when recording the release compiler. |

## Speech evidence

The [recording script](../../tools/build_voice.py) uses the [game’s lines](../../crates/core/src/data.rs), Kokoro v1.0, Heart and Emma in a layered mix. The [asset manifest](../../tools/assets.sha256) identifies the 16 Ogg recordings. The app omits model weights, voice tensors, Python libraries and generation tools.

The [model card](https://huggingface.co/hexgrad/Kokoro-82M/blob/f3ff3571791e39611d31c381e3a41a3af07b4987/README.md) lists Apache-2.0 for the weights and credits StyleTTS 2, Koniwa tnc and SIWIS. The app retains those references and the [voice catalogue](https://huggingface.co/hexgrad/Kokoro-82M/blob/f3ff3571791e39611d31c381e3a41a3af07b4987/VOICES.md). These are [upstream reference hashes](https://huggingface.co/hexgrad/Kokoro-82M/tree/f3ff3571791e39611d31c381e3a41a3af07b4987) for that revision.

| File | SHA-256 |
| --- | --- |
| `kokoro-v1_0.pth` | `496dba118d1a58f5f3db2efc88dbdc216e0483fc89fe6e47ee1f2c53f18ad1e4` |
| `voices/af_heart.pt` | `0ab5709b8ffab19bfd849cd11d98f75b60af7733253ad0d67b12382a102cb4ff` |
| `voices/bf_emma.pt` | `d0a423deabf4a52b4f49318c51742c54e21bb89bbbe9a12141e7758ddb5da701` |

The original production inputs and environment versions are unavailable in this checkout. Matching output hashes establish which clips ship. They cannot establish the exact historical inputs or rights in generated audio. Record the owner’s disposition of this evidence before public distribution. If replacements are needed, follow the [asset review procedure](../content/authoring.md) and preserve the production record.

## Repeat the review

1. Run `just package` on Apple silicon. The initial Cargo metadata query can fetch locked packages. Later checks use the offline cache. Inspect the printed crate count, missing records and inventory SHA-256.
2. Compare the candidate inventory with the last reviewed copy. Check new versions, declarations, source headers, embedded resources and nested notices. A nested file or a supplemental record alone cannot cover the parent crate.
3. For each missing primary text, match the repository and clean Git SHA in the published crate’s `.cargo_vcs_info.json`. Inspect the tree at that revision, retain the text and its SHA-256, and record the licence expression and source in the catalogue. Record any extraction or additional grant. Retire obsolete entries. A stale record or changed file stops generation.
4. After reviewing the diff, update only the approved `inventory_sha256` for the resulting inventory. Run `just validate`, `just package` and `just check-notices`. The last command requires zero gaps, a matching complete digest, exact signed bytes and a valid bundle signature. The digest is a review checkpoint within the source tree. Review changes to both the digest and its inputs.
5. For a public build, review the actual compiler, SDK terms and recording evidence with the release owner. Repeat the checks on the final archive and complete the signing and installation steps in the release procedure. A local pass alone grants no permission to publish.

Source packaging includes the reviewed files needed to rebuild offline once Cargo dependencies are cached. It requires no app, Developer ID or notarization.
