# opinionate-house

The house ruleset for `cargo-opinionate`. Its 14 rules check workspace manifest conventions,
imports and re-exports, and source organization. Each rule is also exported individually, so
a custom binary can select the rules it bundles.

The first crates.io release is being prepared. After publication, depend on it with:

```toml
[dependencies]
opinionate-house = "0.1.0"
```

```rust
fn main() {
    let house = opinionate_house::ruleset();
    assert_eq!(house.name(), "house");
    assert_eq!(house.rules().count(), 14);
}
```

To run these rules from the command line, install `cargo-opinionate`. To bundle them with your
own rules, use `opinionate-cli::main([opinionate_house::ruleset(), custom_rules])`, where
`custom_rules` is your `opinionate::Ruleset`.

Rules default to warnings. A workspace's `opinionate.toml` can set each rule to `allow`, `warn`
or `deny`, and record deliberate exceptions with reasons. Manifest and import rules can offer
safe or unsafe fixes. Source organization rules report findings without moving types.

The source rules inspect syntax: they do not resolve paths inside macro calls, glob-imported
names or macro-generated modules, and skip edition 2015 crates. See the full guide for each
rule's behavior and limitations.

Requires Rust 1.99 or newer. Workspace loading invokes Cargo. Custom source rules should use
`opinionate::syntax`, the framework's exact parser re-export; parser upgrades are breaking
framework changes.

- [API documentation](https://docs.rs/opinionate-house)
- [Full rule, usage and configuration guide](https://github.com/smohekey/cargo-opinionate#readme)

Licensed under either the [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT license](LICENSE-MIT), at your option.
