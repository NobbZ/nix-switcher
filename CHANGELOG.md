CHANGELOG
=========

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

[Unreleased]
------------

### Added

- Repository owner, name and optional branch can be configured through XDG
  configuration files (TOML, YAML or JSON) and `SWITCHER_*` environment
  variables.
- NixOS and Home Manager activation can be configured separately through
  `activators.nixos` and `activators.home_manager`.
- Selectable build runner (`nix`, `nom` or `rom`) through the `runner`
  configuration; `nom` remains the default.
- `completions` subcommand for generating shell completions (stdout only).
- Support for `aarch64-darwin`.
- Unit and end-to-end tests covering configuration, GitHub lookups, command
  execution and the switching flow.

### Changed

- The hard-coded `nobbz/nixos-config` repository and `main` branch have been
  replaced by configurable values.
- Only enabled configurations are built and activated. NixOS activation is
  skipped automatically on hosts without `/etc/NIXOS`.
- NixOS rebuilds use `--elevate=sudo` instead of `--use-remote-sudo`.
- Error handling has moved from `anyhow` to `eyre` and `color-eyre`.
- The Nix package is now built with `rustPlatform.buildRustPackage` and lives
  in `nix/packages/switcher.nix`; the `dream2nix`/`cargo2nix` setup has been
  removed.
- Dependencies have been updated, including `graphql_client` 0.14.0,
  `reqwest` 0.11.23, `serde` 1.0.194, `serde_json` 1.0.110,
  `serde_yaml` 0.9.30, `futures` 0.3.30, `tracing` 0.1.40,
  `tracing-subscriber` 0.3.18 and `url` 2.5.0.
- The Rust toolchain has been updated to 1.88.0, with Rust 1.83 as the minimum
  supported version.

### Fixed

- GitHub token retrieval now uses `gh auth token` instead of parsing
  `~/.config/gh/hosts.yml`.
- Missing required executables (`gh`, plus `nom` or `rom` for the selected
  runner) are reported as errors instead of panicking.
- Command output is now trimmed correctly.
- Hostname retrieval works on macOS.
- Home Manager configuration attribute names are quoted correctly.

0.2.7 (2023-06-26)
------------------

* Dependency updates:
  * `graphql_client` 0.12.0 -> 0.13.0
  * `serde` 1.0.159 -> 1.0.164
  * `serde_json` 1.0.95 -> 1.0.99
  * `serde_yaml` 0.9.19 -> 0.9.22
  * `reqwest` 0.11.16 -> 0.11.18
  * `tracing-subscriber` 0.3.16 -> 0.3.17
  * `anyhow` 1.0.70 -> 1.0.71
  * `url` 2.3.1 -> 2.4.0
* Update Rust toolchain to 1.70.0 and refresh `flake.lock`.

0.2.6 (2023-04-14)
------------------

* Fix Cargo.lock

0.2.5 (2023-04-14)
------------------

* Dependency updates

0.2.4 (2023-03-24)
------------------

* Use `nom` properly by running `nom build` rather than piping into it.
* Check and error if there is no `nom` in `PATH`
* prepare for flake discovery/configuration
