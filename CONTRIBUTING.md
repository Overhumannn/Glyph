# Contributing to Glyph

Build Glyph with Rust 1.96 and the platform dependencies in the [developer guide](docs/development/build-from-source.md). Format or persistence changes should include an isolated regression using synthetic files that the project can distribute.

~~~sh
cargo fmt --all -- --check
cargo clippy --workspace --locked --all-targets --all-features --release -- -D warnings
cargo test --workspace --locked --release
~~~

When reporting an editor issue, include the platform, steps, and expected result. For Word layout, identify the relevant OOXML parts or changed pages if available. Use a minimal synthetic reproduction. [File compatibility](docs/compatibility/file-formats.md)
