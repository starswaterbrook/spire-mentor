# Spire Mentor - minimal Rust engine fork

Engine-only branch targeting Slay the Spire 2 **v0.107.1** with low-cost run branching, resumable choices, deterministic replay checks, and fixes that better match the game’s combat, events, and rewards. The workspace contains `sts2-core` and `sts2-content` plus two local build helpers: `sts2-srchash` fingerprints the source, and `sts2env-derive` generates the engine’s state-hashing code at compile time. The fork omits Mentor's search, agents, UI, assets and model weights.

Maintaining this fork so other projects can pin the simulator to a known game version and use it as a Cargo dependency without bringing in the rest of Mentor.

## Build

Use the Rust compiler recorded in [`sts2-rs/rustc-version.txt`](sts2-rs/rustc-version.txt):

```sh
cargo build --locked --release --manifest-path sts2-rs/Cargo.toml
```

Add `--offline` once dependencies are cached. No installation of the game is needed for this build.

## Provenance

Upstream: [Thomas Friedel's Spire Mentor](https://github.com/tfriedel/spire-mentor), based on `66979787682481dfd0277900e15e64e37ff57afb`; this branch relocates those sources without upgrading the rules. The branch tip is minimal, but the upstream Git history is retained.

See [NOTICE](NOTICE), [LICENSE](LICENSE), and the [engine license](sts2-rs/LICENSE). Slay the Spire 2 belongs to Mega Crit. This fork is unofficial and does not grant rights to the game or its assets.
