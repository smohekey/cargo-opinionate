# Changelog

## 0.1.0

First crates.io release of the CLI and its supporting libraries.

- Provide the `cargo opinionate check`, `fix` and `rules` commands with 14 house rules for
  Cargo workspace manifests, imports, re-exports and source organization.
- Report text and rustc-style JSON diagnostics, configurable rule levels, and deliberate
  exceptions that require reasons and are reported when stale.
- Apply safe fixes by default, with explicit opt-in for unsafe fixes. Preserve CRLF in TOML
  manifests and format changed Rust files with rustfmt.
- Use system Git for fix protections, including submodules, ignored workspaces, nested
  repositories, linked worktrees and sparse indexes supported by the installed Git.
- Expose the `opinionate` framework, `opinionate-house` ruleset and `opinionate-cli` entrypoint
  for custom rules and Cargo subcommands. The framework re-exports its exact rust-analyzer
  parser version as `opinionate::syntax`; parser upgrades are breaking framework changes.
- Include package READMEs and both license texts, and refresh the previously yanked Serde
  and pin-project-lite versions in the lockfile.

The minimum Rust version is 1.99. Workspace tests and installation from the packaged archives
passed on Linux x86-64, macOS ARM64, and Windows x86-64.
