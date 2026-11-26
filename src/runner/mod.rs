use std::path::Path;

use eyre::{ContextCompat, Result};
use mockall_double::double;
use tokio::process::Command;

use crate::config::{Config, RunnerConfig};
#[double]
use crate::system::System;

pub mod nix;
pub mod nom;
pub mod rom;

/// A strategy for building a Nix configuration.
pub trait Runner {
    /// The command that performs the build.
    fn command(&self) -> Command;
}

/// Creates the runner selected by the configuration.
///
/// This is the only place that maps a [`RunnerConfig`] to a concrete
/// [`Runner`] implementation. Callers only ever deal with the trait object,
/// so they never need to name an individual runner type.
///
/// # Errors
///
/// Returns an error if the configured runner cannot be constructed, for
/// example because its executable could not be found in `PATH`.
pub async fn from_config(
    system: &System,
    config: &Config,
    nixos_config: Option<&str>,
    home_config: &str,
    out_link: &Path,
) -> Result<Box<dyn Runner + Send + Sync>> {
    let runner = config.runner.unwrap_or_default();

    Ok(match runner {
        RunnerConfig::Nix => Box::new(nix::Nix::from_config(
            config,
            nixos_config,
            home_config,
            out_link,
        )?),
        RunnerConfig::Nom => Box::new(
            nom::Nom::from_config(system, config, nixos_config, home_config, out_link).await?,
        ),
        RunnerConfig::Rom => Box::new(
            rom::Rom::from_config(system, config, nixos_config, home_config, out_link).await?,
        ),
    })
}

/// The pieces of a `nix build` invocation shared by all runners.
pub(crate) struct BuildArgs {
    /// Flags that configure the build itself.
    pub(crate) flags: Vec<String>,
    /// Flake installables that should be built.
    pub(crate) targets: Vec<String>,
}

/// Builds the common `nix build` arguments shared by all runners.
pub(crate) fn build_args(
    config: &Config,
    nixos_config: Option<&str>,
    home_config: &str,
    out_link: &Path,
) -> Result<BuildArgs> {
    let out_link = out_link
        .to_str()
        .wrap_err_with(|| format!("converting {out_link:?} to UTF-8"))?;

    let flags = vec![
        "--keep-going".to_owned(),
        "-L".to_owned(),
        "--out-link".to_owned(),
        out_link.to_owned(),
    ];

    let mut targets = Vec::new();

    if let Some(true) | None = config.activators.nixos {
        if let Some(nixos_config) = nixos_config {
            targets.push(nixos_config.to_owned());
        }
    }

    if config.activators.home_manager {
        targets.push(home_config.to_owned());
    }

    Ok(BuildArgs { flags, targets })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ActivatorConfig;

    fn config(runner: Option<RunnerConfig>) -> Config {
        Config {
            runner,
            activators: ActivatorConfig {
                nixos: Some(true),
                home_manager: true,
            },
            ..Config::default()
        }
    }

    fn command_parts(command: &Command) -> (String, Vec<String>) {
        let command = command.as_std();
        let program = command.get_program().to_string_lossy().into_owned();
        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();

        (program, args)
    }

    #[tokio::test]
    async fn nix_runner_is_selected_and_receives_build_targets() {
        let system = System::default();
        let config = config(Some(RunnerConfig::Nix));

        let runner = from_config(
            &system,
            &config,
            Some("nixos-target"),
            "home-target",
            Path::new("/tmp/result"),
        )
        .await
        .expect("creating nix runner");

        let (program, args) = command_parts(&runner.command());

        assert_eq!("nix", program);
        assert_eq!(
            vec![
                "build",
                "--keep-going",
                "-L",
                "--out-link",
                "/tmp/result",
                "nixos-target",
                "home-target",
            ],
            args
        );
    }

    #[tokio::test]
    async fn nom_is_the_default_runner() {
        let mut system = System::default();
        system
            .expect_find_nom()
            .returning(|| Ok(Some("nom".into())));

        let runner = from_config(
            &system,
            &config(None),
            Some("nixos-target"),
            "home-target",
            Path::new("/tmp/result"),
        )
        .await
        .expect("creating default runner");

        let (program, _) = command_parts(&runner.command());

        assert_eq!("nom", program);
    }

    #[tokio::test]
    async fn rom_runner_is_selected() {
        let mut system = System::default();
        system
            .expect_find_rom()
            .returning(|| Ok(Some("rom".into())));

        let runner = from_config(
            &system,
            &config(Some(RunnerConfig::Rom)),
            None,
            "home-target",
            Path::new("/tmp/result"),
        )
        .await
        .expect("creating rom runner");

        let (program, args) = command_parts(&runner.command());

        assert_eq!("rom", program);
        assert_eq!(
            vec![
                "build",
                "home-target",
                "--",
                "--keep-going",
                "-L",
                "--out-link",
                "/tmp/result",
            ],
            args
        );
    }

    #[tokio::test]
    async fn missing_monitor_executable_is_an_error() {
        let mut system = System::default();
        system.expect_find_nom().returning(|| Ok(None));

        let error = from_config(
            &system,
            &config(Some(RunnerConfig::Nom)),
            None,
            "home-target",
            Path::new("/tmp/result"),
        )
        .await
        .err()
        .expect("missing nom should fail");

        assert!(error.to_string().contains("nom"));
    }

    #[tokio::test]
    async fn disabled_activators_are_not_passed_to_the_build() {
        let system = System::default();
        let config = Config {
            runner: Some(RunnerConfig::Nix),
            activators: ActivatorConfig {
                nixos: Some(false),
                home_manager: false,
            },
            ..Config::default()
        };

        let runner = from_config(
            &system,
            &config,
            Some("nixos-target"),
            "home-target",
            Path::new("/tmp/result"),
        )
        .await
        .expect("creating nix runner");

        let (_, args) = command_parts(&runner.command());

        assert_eq!(
            vec!["build", "--keep-going", "-L", "--out-link", "/tmp/result"],
            args
        );
    }
}
