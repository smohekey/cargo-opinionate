# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0](https://github.com/smohekey/cargo-opinionate/releases/tag/cargo-opinionate-v0.1.0) - 2026-12-22

### Added

- *(cli)* replace Gitana status checks with system Git
- *(house)* rules for source organisation
- *(house)* rules for imports and re-exports
- check and fix a workspace's manifests against the house rules

### Fixed

- preserve CRLF manifest edits and stabilize Windows fixtures
- *(cli)* treat a workspace its repository ignores as outside version control

### Other

- prepare the 0.1.0 release with release-plz
- verify release archives across supported platforms
- *(release)* prepare crates.io package contents and documentation
- the source rules, the exception `file` key and rustfmt after fix
- *(gitana)* repin to d9a819fb, whose status refuses what git's does
- *(workspace)* bootstrap the cargo-opinionate Rust workspace
