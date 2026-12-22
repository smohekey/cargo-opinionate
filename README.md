# cargo-opinionate

An opinionated linter for rust.

## Installation

`cargo-opinionate` is a cargo subcommand: once the `cargo-opinionate` binary is on your `PATH`,
cargo runs it as `cargo opinionate`. Build it with Rust and Cargo 1.99 or newer. Install it
from the repository root with:

```sh
cargo install --locked --path crates/cargo-opinionate
```

Make sure Cargo's installation bin directory (normally `~/.cargo/bin`) is on `PATH` in the
environment running the command, including agent sessions. Repeat the checkout command after
updating the checkout to install a newer build.

The first crates.io release is being prepared; it has not been published yet. After `0.1.0`
is published, the pinned installation command will be:

```sh
cargo install --locked cargo-opinionate --version 0.1.0
```

Repeat that command with the desired published version to update the installed tool.

Running `check` and `rules` requires Cargo to load workspaces. By default, `fix` also needs
`git` on `PATH` to inspect the work tree before writing. Source fixes use rustfmt, supplied by
`rustup component add rustfmt` when using rustup. CI tests and rehearses package installation on
Linux x86-64, macOS ARM64, and Windows x86-64. Git 2.39.5 also passed the Linux ARM64 rehearsal.
Installation from crates.io will be verified after publication.

## Usage

```sh
cargo opinionate check   # report what doesn't follow the rules
cargo opinionate fix     # apply the fixes that keep behaviour the same, then report what's left
cargo opinionate rules   # list the rules and the level each runs at
```

`check` and `fix` exit with 0 when no deny-level findings remain, including when they report
warnings; 1 when a finding is at `deny`; and 2 when a workspace, configuration, source, usage or
fix-protection error prevents completion. All house rules default to warnings.

`cargo opinionate check --message-format json` writes rustc-style diagnostic JSON to stdout.
Progress, summaries, operational warnings and errors go to stderr, including in JSON mode.

Each fix is either safe, keeping the build and its behaviour the same, or unsafe: inheriting a
different edition, say, or turning on lints that may report new warnings. `fix` applies the safe
ones, and `fix --unsafe-fixes` the unsafe ones too. It then formats the Rust files it changed, and
only those, as `cargo fmt` would (`$RUSTFMT` names the rustfmt to run). `fix` rewrites files, so it
refuses a work tree with uncommitted changes (`--allow-dirty`) or one outside version control
(`--allow-no-vcs`). It counts changes as `git status` does, inside submodules too, with their
ignore settings. Sparse indexes are supported when the installed Git supports them. Git variables
that redirect the repository or index are ignored so the check covers the workspace on disk.

## Rules

The `house` ruleset:

| Rule | Wants |
|---|---|
| `house::inherit-workspace-package` | Members inherit each field `[workspace.package]` defines, rather than setting or omitting it. |
| `house::workspace-lints` | Members take the workspace's lints with `[lints] workspace = true`. |
| `house::workspace-dependencies` | Members take each dependency from `[workspace.dependencies]` with `dep.workspace = true`. |
| `house::versioned-internal-dependencies` | A path dependency on a workspace member also states its version. |
| `house::required-clippy-lints` | The workspace enables clippy's `self_named_module_files`, `wildcard_imports` and `disallowed_macros`, and its `clippy.toml` disallows `async_trait::async_trait`. |
| `house::prefixed-imports` | A `use` of something in the crate starts with `self::`, `super::` or `crate::`. |
| `house::grouped-imports` | The imports from one module are one `use`, as rustfmt's `imports_granularity = "Module"` groups them. |
| `house::parent-reexports` | A module re-exports the `pub` items of the private modules it declares, and the `pub(crate)` ones used outside them (library crates). |
| `house::reexported-paths` | A path reaches an item through its parent's re-export, `crate::a::Bar`, not through the child declaring it, `crate::a::foo::Bar`. |
| `house::foreign-reexports` | A module re-exports only its own items and what its own child modules declare or re-export. |
| `house::one-type-per-file` | A type that needs a file of its own doesn't share one with another such type. |
| `house::ancillary-types` | A type without impls that only one type uses lives in that type's file. |
| `house::type-named-files` | A file holding a type that needs a file of its own is named after it, in snake case. |
| `house::wiring-only-mod-rs` | A `mod.rs` holds only `mod`, `use` and `extern crate` items. |

The source rules read the syntax, so they don't see paths inside macro calls, the names a glob
brings in, or modules a macro generates, and edition 2015 crates are left out.

The source-organisation rules sort a crate's structs, enums, unions and traits by where they
belong:

- **A file of its own:** a trait; a type with impls of its own (derives don't count); a type that
  more than one type uses; or a type that no type uses but another file names. A re-export
  doesn't count as naming it.
- **Its user's file:** a type with no impls that exactly one type uses lives in that type's file,
  or beside an impl of it whose signature uses it.
- **Where it is:** a type with no impls that no type uses, and only its own file names, is a
  helper of that file's functions.

A type uses another when it names it in its definition (fields, variants, generics, a trait's
items) or in its impls' signatures, but not in their bodies. Each module is checked on its own:
an inline module, a test module among them, apart from its file. In a file, the type named after
the file keeps it (or failing that, one named after it with underscores ignored, or the first).
A crate root may hold types without impls, such as small value types. Test code is checked like
the rest. These rules report only; moving a type is left to you.

Conventions clippy already checks aren't checked again: `required-clippy-lints` makes sure clippy is
told to check them.

## Configuration

`opinionate.toml`, in the workspace root, sets rule levels and records deliberate exceptions:

```toml
[rules]
"house::workspace-lints" = "deny"           # allow, warn (the default) or deny

[[exceptions]]
rule = "house::workspace-lints"
package = "my-ffi-crate"
reason = "Needs unsafe for FFI, so it declares its own [lints.rust]."

[[exceptions]]
rule = "house::workspace-dependencies"
package = "my-host"
dependency = "cap-std-host"                 # optional: only this dependency
reason = "Needs cap-std 3.x; the workspace is on 4.x."

[[exceptions]]
rule = "house::foreign-reexports"
package = "my-api"
file = "crates/my-api/src/prelude.rs"       # optional: only this file, from the workspace root
reason = "The prelude gathers the common items in one place on purpose."
```

An unknown key or rule, or an exception without a reason, is an error; an exception that no longer
matches anything is reported, so stale ones don't linger.

For CI, commit `opinionate.toml` with the rules you want enforced set to `deny`, then run
`cargo opinionate check`. The `house::workspace-lints` setting above makes that rule fail the
check when it reports a finding. Warning-only findings leave the exit code at 0. Record
deliberate exceptions with reasons rather than relying on an agent's local settings.

## Your own rules

The rules are plain Rust: a rule implements `opinionate::Rule`, rules are grouped into an
`opinionate::Ruleset`, and a binary hands the rulesets it bundles to `opinionate_cli::main`:

```rust
fn main() -> std::process::ExitCode {
    opinionate_cli::main([opinionate_house::ruleset(), my_rules::ruleset()])
}
```

A rule about Rust source reads `Workspace::sources()`: each target's crate, its modules as rustc
finds them, and their files, parsed with rust-analyzer's parser. `opinionate` re-exports the exact
version it uses (`0.0.364`) as `opinionate::syntax`, so a ruleset always builds against the same
one. Custom source rules should use that re-export instead of a separate parser dependency.
Upgrading the parser is a breaking framework change, even if the framework's own types stay
the same.

The workspace's crates:

- `opinionate`: the framework (rules, diagnostics, fixes, config).
- `opinionate-house`: the house ruleset.
- `opinionate-cli`: the command line, for binaries that bundle rulesets.
- `cargo-opinionate`: the `cargo opinionate` binary, with the house ruleset.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or
  <http://opensource.org/licenses/MIT>)

at your option.

### Verifying release packages

Run `cargo test --workspace --locked` and `cargo xtask verify-release` from a clean checkout.
The second command builds and installs the four extracted package archives into a temporary
directory, compiles the library examples, and exercises the installed command. Its report is
written to `target/release-verification/report.txt`. Use `--offline` with an already populated
Cargo cache or `--allow-dirty` for a development run. Installation from crates.io is checked
separately once the packages are published.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
