CHANGELOG
=========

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
