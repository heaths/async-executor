# AGENTS.md

Rust crate: `async-executor` (`edition = 2024`, `publish = false`). Keep this file short.

Purpose

- Capability-based async executor abstraction.
- Prefer narrow traits/modules over a single runtime facade.
- Preserve the distinction between `Send` spawning and local/non-`Send` spawning.
- Keep timers usable even when runtime timer futures are not `Send`.
- Keep `fs` and `net` small and example-oriented; do not force a fake universal IO model.

Why the split exists

- Different runtimes line up on a small shared core, but diverge on locality, task handles/abort, blocking, UDP/networking, resettable timers, and affinity.
- Small traits let callers depend only on what they need, and let adapters compose mixed capabilities from different runtimes.
- Portable async boundaries often use boxed/pinned futures; avoid assuming more shared surface than the runtimes actually provide.

Project structure

- `src/lib.rs`: exports `executor`, `fs`, `net`, `time`; `future.rs` is internal support.
- `src/executor.rs`: spawning capabilities.
- `src/time.rs`: clock, timer, timeout, budget.
- `src/fs.rs`, `src/net.rs`: intentionally small surfaces.
- `examples/`: per-runtime examples behind optional features.

Local facts

- Optional example features: `example-tokio`, `example-monoio`, `example-async-std`, `example-smol`, `example-glommio`.
- `glommio` is disabled on macOS by target cfg.
- Toolchain components: `cargo`, `clippy`, `rustfmt`.

Crate download sources analyzed

- `anyspawn@0.5.3`: `https://crates.io/api/v1/crates/anyspawn/0.5.3/download`
- `aws-smithy-async@1.2.6`: `https://crates.io/api/v1/crates/aws-smithy-async/1.2.6/download`
- `hickory-proto@0.25.2`: `https://crates.io/api/v1/crates/hickory-proto/0.25.2/download`
- `hyper@1.10.1`: `https://crates.io/api/v1/crates/hyper/1.10.1/download`
- `quinn@0.11.9`: `https://crates.io/api/v1/crates/quinn/0.11.9/download`
- `tor-rtcompat@0.43.0`: `https://crates.io/api/v1/crates/tor-rtcompat/0.43.0/download`
- `typespec_client_core@1.0.0`: `https://crates.io/api/v1/crates/typespec_client_core/1.0.0/download`
