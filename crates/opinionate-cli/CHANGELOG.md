# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0](https://github.com/smohekey/cargo-opinionate/releases/tag/opinionate-cli-v0.1.0) - 2026-12-22

### Added

- *(cli)* replace Gitana status checks with system Git
- *(cli)* format the Rust files a fix changed, as cargo fmt would
- *(opinionate)* read a workspace's Rust source for rules
- check and fix a workspace's manifests against the house rules

### Fixed

- *(cli)* treat a workspace its repository ignores as outside version control

### Other

- verify release archives across supported platforms
- *(release)* prepare crates.io package contents and documentation
- give cargo-opinionate's own types files of their own
- *(gitana)* repin to d9a819fb, whose status refuses what git's does
