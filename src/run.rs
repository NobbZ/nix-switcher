use std::{
    future::Future, path::{Path, PathBuf}
};

use eyre::{ensure, Result};
use futures::future;
use mockall_double::double;
use tokio::process::Command;
use tracing::Instrument;

#[double]
use crate::system::System;
use crate::{config::Config, format_nixos_config, runner};

/// Formats the flake URL pointing at the given commit.
pub fn flake_url(owner: &str, repo: &str, sha1: &str) -> String {
    format!("github:{owner}/{repo}?ref={sha1}")
}

/// The flake reference used by `nixos-rebuild`.
pub fn nixos_rebuild_target(flake_url: &str, host: &str) -> String {
    format!("{flake_url}#{host}")
}

/// The flake reference used to build the Home Manager activation package.
pub fn home_manager_config_target(flake_url: &str, user: &str, host: &str) -> String {
    format!("{flake_url}#homeConfigurations.\"{user}@{host}\".activationPackage")
}

/// The flake reference used by `home-manager`.
pub fn home_manager_target(flake_url: &str, user: &str, host: &str) -> String {
    format!("{flake_url}#{user}@{host}")
}

/// The out link used by `nom` for the build result.
pub fn out_link(temp: &str) -> PathBuf {
    Path::new(temp).join("result")
}

/// Assembles the arguments for the `nixos-rebuild` invocation.
pub fn nixos_switch_args(nixos_rebuild: &str) -> Vec<String> {
    ["switch", "--elevate=sudo", "--flake", nixos_rebuild]
        .into_iter()
        .map(String::from)
        .collect()
}

/// Whether the NixOS configuration should be activated.
pub fn activates_nixos(conf: &Config, nixos_config: Option<&str>) -> bool {
    matches!(conf.activators.nixos, Some(true) | None) && nixos_config.is_some()
}

/// Whether the Home Manager configuration should be activated.
pub fn activates_home_manager(conf: &Config) -> bool {
    conf.activators.home_manager
}

/// Retrieves all required information, builds the configuration and activates it.
///
/// The `sha1_promise` is provided by the caller to allow retrieving the latest
/// commit of the configuration repository concurrently to gathering local
/// system information.
///
/// # Errors
///
/// Returns an error if any of the gathered information can not be retrieved,
/// a dependency is missing or spawning a command fails.
pub async fn run<F>(system: &System, conf: &Config, sha1_promise: F) -> Result<()>
where
    F: Future<Output = Result<String>>,
{
    tracing::info!("Gathering info");

    let host_promise = system.get_hostname();
    let user_promise = system.get_username();
    let temp_promise = system.get_tempfldr();
    let gh_promise = system.find_gh();

    let info_promise = future::join4(sha1_promise, host_promise, user_promise, temp_promise)
        .instrument(tracing::trace_span!("gathering info"));

    let (gh_res, (sha1_res, host_res, user_res, temp_res)) = future::join(gh_promise, info_promise)
        .instrument(tracing::trace_span!("awaiting data collection"))
        .await;

    let (sha1, host, user, temp, gh) = (sha1_res?, host_res?, user_res?, temp_res?, gh_res?);

    tracing::info!(%sha1, %host, %user, %temp, ?gh, "Gathered info");

    ensure!(
        gh.is_some(),
        "GH-CLI was not found, please install it and make sure it is in the `PATH`"
    );

    tracing::info!("Building strings");

    let rc = &conf.repo;
    let flake_url = flake_url(&rc.owner, &rc.repo, &sha1);
    let nixos_config = format_nixos_config(system, &flake_url, &host).await;
    let nixos_rebuild = nixos_rebuild_target(&flake_url, &host);
    let home_config = home_manager_config_target(&flake_url, &user, &host);
    let home_manager = home_manager_target(&flake_url, &user, &host);
    let out_link = out_link(&temp);

    tracing::info!(%flake_url, ?nixos_config, %nixos_rebuild, ?out_link, "Built strings");
    tracing::info!(%home_config, %home_manager, "Built activation targets");
    tracing::info!("Starting to build");

    let mut build_command = runner::from_config(
        system,
        conf,
        nixos_config.as_deref(),
        &home_config,
        &out_link,
    )
    .await?
    .command();

    system
        .spawn_command(&mut build_command)
        .instrument(tracing::debug_span!("build"))
        .await?;

    tracing::info!("Finished building");

    if activates_nixos(conf, nixos_config.as_deref()) {
        tracing::info!(%host, "Switching system configuration");

        let switch_args = nixos_switch_args(&nixos_rebuild);

        system
            .spawn_command(Command::new("nixos-rebuild").args(switch_args))
            .instrument(tracing::debug_span!("nixos_switch"))
            .await?;

        tracing::info!(%host, "Switched system configuration");
    } else {
        tracing::info!(%host, "Not a NixOS, skipping activation");
    }

    tracing::info!(%user, %host, "Switching user configuration");

    if activates_home_manager(conf) {
        system
            .spawn_command(Command::new("home-manager").args(["switch", "--flake", &home_manager]))
            .instrument(tracing::debug_span!("home_switch"))
            .await?;
    }

    tracing::info!(%user, %host, "Switched user configuration");
    tracing::info!(%temp, "Cleaning up");

    system
        .spawn_command(Command::new("rm").args(["-rfv", &temp]))
        .await?;

    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use std::{
        os::unix::process::ExitStatusExt, process::ExitStatus, sync::{Arc, Mutex}
    };

    use super::*;
    use crate::config::{ActivatorConfig, RepoConfig, RunnerConfig};

    fn config(nixos: Option<bool>, home_manager: bool) -> Config {
        Config {
            repo: RepoConfig {
                owner: "example".into(),
                repo: "config".into(),
                branch: None,
            },
            activators: ActivatorConfig {
                nixos,
                home_manager,
            },
            runner: RunnerConfig::Nom,
        }
    }

    fn exit_ok() -> Result<ExitStatus, crate::system::SystemError> {
        Ok(ExitStatus::from_raw(0))
    }

    /// Records all commands the system is asked to spawn.
    #[derive(Clone, Default)]
    struct Recorder {
        commands: Arc<Mutex<Vec<String>>>,
    }

    impl Recorder {
        fn record(&self, cmd: &mut Command) {
            self.commands
                .lock()
                .expect("lock poisoned")
                .push(format!("{cmd:?}"));
        }

        fn commands(&self) -> Vec<String> {
            self.commands.lock().expect("lock poisoned").clone()
        }
    }

    fn base_system(nixos: bool, nom: Option<&'static str>, gh: Option<&'static str>) -> System {
        let mut system = System::default();

        system.expect_is_nixos().return_const(nixos);
        system
            .expect_get_username()
            .returning(|| Ok("alice".into()));
        system
            .expect_get_tempfldr()
            .returning(|| Ok("/tmp/switcher-test".into()));
        system
            .expect_find_nom()
            .returning(move || Ok(nom.map(String::from)));
        system
            .expect_find_gh()
            .returning(move || Ok(gh.map(String::from)));

        system
    }

    fn expect_spawn_ok(system: &mut System, recorder: &Recorder) {
        let rec = recorder.clone();
        system
            .expect_spawn_command()
            .times(0..)
            .returning(move |cmd| {
                rec.record(cmd);
                exit_ok()
            });
    }

    fn mock_system(
        recorder: &Recorder,
        nixos: bool,
        nom: Option<&'static str>,
        gh: Option<&'static str>,
    ) -> System {
        let mut system = base_system(nixos, nom, gh);

        system
            .expect_get_hostname()
            .returning(|| Ok("nixos".into()));
        expect_spawn_ok(&mut system, recorder);

        system
    }

    #[test]
    fn flake_url_contains_commit() {
        assert_eq!(
            "github:example/config?ref=0123456789abcdef",
            flake_url("example", "config", "0123456789abcdef")
        );
    }

    #[test]
    fn flake_references_are_formatted() {
        let flake = "github:example/config?ref=abc";

        assert_eq!(
            "github:example/config?ref=abc#nixos",
            nixos_rebuild_target(flake, "nixos")
        );
        assert_eq!(
            "github:example/config?ref=abc#homeConfigurations.\"alice@nixos\".activationPackage",
            home_manager_config_target(flake, "alice", "nixos")
        );
        assert_eq!(
            "github:example/config?ref=abc#alice@nixos",
            home_manager_target(flake, "alice", "nixos")
        );
    }

    #[test]
    fn out_link_is_named_result() {
        assert_eq!(Path::new("/tmp/foo/result"), out_link("/tmp/foo"));
    }

    #[test]
    fn nixos_switch_args_use_the_flake_reference() {
        assert_eq!(
            vec![
                "switch",
                "--elevate=sudo",
                "--flake",
                "github:example/config?ref=abc#nixos",
            ],
            nixos_switch_args("github:example/config?ref=abc#nixos")
        );
    }

    #[tokio::test]
    async fn nixos_flow_spawns_all_commands_in_order() {
        let recorder = Recorder::default();
        let system = mock_system(&recorder, true, Some("/bin/nom"), Some("/bin/gh"));
        let conf = config(Some(true), true);

        run(&system, &conf, async { Ok("abc123".to_string()) })
            .await
            .expect("running switcher");

        let commands = recorder.commands();
        assert_eq!(4, commands.len(), "{commands:#?}");
        assert!(commands[0].contains("nom"), "{commands:#?}");
        assert!(
            commands[0].contains("github:example/config?ref=abc123"),
            "{commands:#?}"
        );
        assert!(commands[1].contains("nixos-rebuild"), "{commands:#?}");
        assert!(commands[2].contains("home-manager"), "{commands:#?}");
        assert!(commands[3].contains("rm"), "{commands:#?}");
        assert!(commands[3].contains("/tmp/switcher-test"), "{commands:#?}");
    }

    #[tokio::test]
    async fn non_nixos_skips_system_switch() {
        let recorder = Recorder::default();
        let system = mock_system(&recorder, false, Some("/bin/nom"), Some("/bin/gh"));
        let conf = config(None, true);

        run(&system, &conf, async { Ok("abc123".to_string()) })
            .await
            .expect("running switcher");

        let commands = recorder.commands();
        assert_eq!(3, commands.len(), "{commands:#?}");
        assert!(!commands.iter().any(|cmd| cmd.contains("nixos-rebuild")));
    }

    #[tokio::test]
    async fn disabled_nixos_activator_skips_system_switch() {
        let recorder = Recorder::default();
        let system = mock_system(&recorder, true, Some("/bin/nom"), Some("/bin/gh"));
        let conf = config(Some(false), true);

        run(&system, &conf, async { Ok("abc123".to_string()) })
            .await
            .expect("running switcher");

        let commands = recorder.commands();
        assert_eq!(3, commands.len(), "{commands:#?}");
        assert!(!commands.iter().any(|cmd| cmd.contains("nixos-rebuild")));
        assert!(!commands[0].contains("#nixos"), "{commands:#?}");
    }

    #[tokio::test]
    async fn disabled_home_manager_activator_skips_user_switch() {
        let recorder = Recorder::default();
        let system = mock_system(&recorder, true, Some("/bin/nom"), Some("/bin/gh"));
        let conf = config(Some(true), false);

        run(&system, &conf, async { Ok("abc123".to_string()) })
            .await
            .expect("running switcher");

        let commands = recorder.commands();
        assert_eq!(3, commands.len(), "{commands:#?}");
        assert!(!commands.iter().any(|cmd| cmd.contains("home-manager")));
    }

    #[tokio::test]
    async fn missing_nom_is_an_error_and_spawns_nothing() {
        let recorder = Recorder::default();
        let system = mock_system(&recorder, true, None, Some("/bin/gh"));
        let conf = config(Some(true), true);

        let err = run(&system, &conf, async { Ok("abc123".to_string()) })
            .await
            .expect_err("nom is missing");

        assert!(err.to_string().contains("nom"));
        assert!(recorder.commands().is_empty());
    }

    #[tokio::test]
    async fn missing_gh_is_an_error_and_spawns_nothing() {
        let recorder = Recorder::default();
        let system = mock_system(&recorder, true, Some("/bin/nom"), None);
        let conf = config(Some(true), true);

        let err = run(&system, &conf, async { Ok("abc123".to_string()) })
            .await
            .expect_err("gh is missing");

        assert!(err.to_string().contains("GH-CLI"));
        assert!(recorder.commands().is_empty());
    }

    #[tokio::test]
    async fn sha1_errors_are_propagated() {
        let recorder = Recorder::default();
        let system = mock_system(&recorder, true, Some("/bin/nom"), Some("/bin/gh"));
        let conf = config(Some(true), true);

        let err = run(&system, &conf, async { Err(eyre::eyre!("no network")) })
            .await
            .expect_err("sha1 retrieval failed");

        assert!(err.to_string().contains("no network"));
        assert!(recorder.commands().is_empty());
    }

    #[tokio::test]
    async fn hostname_errors_are_propagated() {
        let recorder = Recorder::default();
        let mut system = base_system(true, Some("/bin/nom"), Some("/bin/gh"));
        system.expect_get_hostname().returning(|| {
            Err(crate::system::SystemError::HostnameError(Box::new(
                crate::system::SystemError::CommandError(
                    "hostname".into(),
                    std::io::Error::new(std::io::ErrorKind::NotFound, "missing"),
                ),
            )))
        });
        expect_spawn_ok(&mut system, &recorder);
        let conf = config(Some(true), true);

        let err = run(&system, &conf, async { Ok("abc123".to_string()) })
            .await
            .expect_err("hostname retrieval failed");

        assert!(err.to_string().contains("hostname"));
        assert!(recorder.commands().is_empty());
    }

    #[tokio::test]
    async fn spawn_errors_are_propagated() {
        let mut system = base_system(true, Some("/bin/nom"), Some("/bin/gh"));
        system
            .expect_get_hostname()
            .returning(|| Ok("nixos".into()));
        system.expect_spawn_command().returning(|_| {
            Err(crate::system::SystemError::CommandError(
                "nom".into(),
                std::io::Error::new(std::io::ErrorKind::NotFound, "missing"),
            ))
        });
        let conf = config(Some(true), true);

        let err = run(&system, &conf, async { Ok("abc123".to_string()) })
            .await
            .expect_err("spawning failed");

        assert!(err.to_string().contains("nom"));
    }
}
