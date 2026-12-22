# opinionate-cli

The command line for binaries that bundle `opinionate` rulesets. It provides `check`, `fix` and
`rules`, text or rustc-style JSON diagnostics, configuration loading and guarded file updates.
Use it when building a custom Cargo subcommand. Install `cargo-opinionate` to run the supplied
house rules directly.

The first crates.io release is being prepared. After publication, a custom binary can use:

```toml
[[bin]]
name = "cargo-opinionate"
path = "src/main.rs"

[dependencies]
opinionate-cli = "0.1.0"
opinionate-house = "0.1.0"
```

```rust
fn main() -> std::process::ExitCode {
    opinionate_cli::main([opinionate_house::ruleset()])
}
```

Use the Cargo target name `cargo-opinionate` so `cargo opinionate check` supplies the
`opinionate` command word the library parses. A different executable name does not change that
parser. Choose either the supplied binary or your custom one for the installation on `PATH`.
Additional `opinionate::Ruleset` values can be passed to `main` alongside the house ruleset.

Requires Rust 1.99 or newer to build and Cargo to load workspaces. `check` and `rules` do not
probe Git. By default, `fix` invokes the installed `git` to inspect the containing repository,
including submodules, before writing. It refuses uncommitted changes, missing version control
and uncovered member directories unless the corresponding explicit override is used. Source
fixes invoke rustfmt; `$RUSTFMT` can select the executable.

Successful checks, including warning-only findings, exit with 0. Deny-level findings exit with
1. Workspace, configuration, source, usage or fix-protection errors exit with 2. JSON diagnostics
are written to stdout; progress, warnings and operational errors use stderr.

- [API documentation](https://docs.rs/opinionate-cli)
- [Full usage, configuration and rule guide](https://github.com/smohekey/cargo-opinionate#readme)

Licensed under either the [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT license](LICENSE-MIT), at your option.
