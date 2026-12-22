# opinionate

The framework behind `cargo-opinionate`, an opinionated linter for Rust. Use it to write rules,
group them into rulesets, and check Cargo workspaces. Rules can report diagnostics and propose
safe or unsafe fixes; workspace configuration controls levels and reasoned exceptions.

The first crates.io release is being prepared. After publication, depend on it with:

```toml
[dependencies]
opinionate = "0.1.0"
```

This rule reports members that have not inherited the workspace's license:

```rust
use opinionate::{Diagnostic, Report, Rule, Ruleset, Workspace};

struct InheritLicense;

impl Rule for InheritLicense {
    fn id(&self) -> &'static str {
        "inherit-license"
    }

    fn summary(&self) -> &'static str {
        "Members inherit the workspace license."
    }

    fn check(&self, workspace: &Workspace, report: &mut Report) {
        for member in workspace.members() {
            let inherited = member
                .manifest()
                .table()
                .get("package")
                .and_then(|package| package.get("license"))
                .and_then(|license| license.get("workspace"))
                .and_then(|value| value.as_bool())
                == Some(true);
            if !inherited {
                report.emit(
                    Diagnostic::new("inherit the workspace license")
                        .package(member.name()),
                );
            }
        }
    }
}

fn main() {
    let ruleset = Ruleset::new("custom").with(InheritLicense);
    assert_eq!(ruleset.name(), "custom");
    assert_eq!(ruleset.rules().count(), 1);
}
```

For the existing house rules, use `opinionate-house`. To bundle rules into a Cargo subcommand,
use `opinionate-cli`. To run the supplied tool, install `cargo-opinionate` instead.

Requires Rust 1.99 or newer. Loading a workspace invokes Cargo. Source rules use
rust-analyzer's parser, re-exported as `opinionate::syntax` at exactly version `0.0.364`.
Use that re-export when implementing source rules: upgrading it is a breaking change to the
framework, even if the framework's own types do not change.

- [API documentation](https://docs.rs/opinionate)
- [Full usage, configuration and rule guide](https://github.com/smohekey/cargo-opinionate#readme)

Licensed under either the [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT license](LICENSE-MIT), at your option.
