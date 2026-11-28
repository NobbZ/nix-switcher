use std::io::{self, Write};

use clap::{crate_authors, Args, CommandFactory, Parser, Subcommand};
use clap_complete::{generate, Shell};
use eyre::{ensure, Result};
use microxdg::XdgApp;

use crate::{config::Config, provider::github::Github, run::run};

#[derive(Debug, Parser)]
#[command(version = crate::VERSION, author = crate_authors!())]
pub struct SwParser {
    #[command(subcommand)]
    pub command: Option<SubCommand>,
}

#[derive(Debug, Subcommand)]
#[command()]
pub enum SubCommand {
    /// Generate shell completions
    Completions(Completions),
}

#[derive(Debug, Args)]
#[command()]
pub struct Completions {
    /// Shell to generate completions for
    #[clap()]
    pub shell: Shell,

    /// filename to write the completions to (- for stdout)
    #[clap(short, long, default_value = "-")]
    pub file: String,
}

impl Completions {
    /// Writes the generated shell completions to `writer`.
    ///
    /// # Errors
    ///
    /// Returns an error if a destination other than stdout is requested.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<()> {
        ensure!(
            self.file == "-",
            "Writing completions elsewhere than stdout is currently not supported"
        );

        let mut app = <SwParser as CommandFactory>::command();
        generate(self.shell, &mut app, "switcher", writer);

        Ok(())
    }
}

/// Executes the parsed command line arguments.
///
/// # Errors
///
/// Returns an error if the configuration can not be loaded, a dependency is
/// missing or the switch fails.
pub async fn execute(args: SwParser, github: &Github<'_>) -> Result<()> {
    if let Some(SubCommand::Completions(completions)) = args.command {
        return completions.write_to(&mut io::stdout());
    }

    let xdg_app = XdgApp::new("switcher")?;

    let conf: Config = Config::figment(&xdg_app)?.extract()?;

    let rc = &conf.repo;
    let sha1_promise = github.latest_commit(&rc.owner, &rc.repo, rc.branch.as_deref());

    run(github.system(), &conf, sha1_promise).await
}

#[cfg(test)]
mod tests {
    use clap_complete::Shell;
    use mockall_double::double;

    use super::*;
    #[double]
    use crate::system::System;

    fn parse(args: &[&str]) -> SwParser {
        SwParser::try_parse_from(args).expect("parsing arguments")
    }

    #[test]
    fn no_subcommand_is_valid() {
        let parser = SwParser::try_parse_from(["switcher"]).expect("parsing without args");

        assert!(parser.command.is_none());
    }

    #[test]
    fn completions_defaults_to_stdout() {
        let parser =
            SwParser::try_parse_from(["switcher", "completions", "bash"]).expect("parsing");

        let SubCommand::Completions(completions) = parser.command.expect("subcommand");
        assert_eq!(Shell::Bash, completions.shell);
        assert_eq!("-", completions.file);
    }

    #[test]
    fn completions_accepts_a_custom_file() {
        let parser = SwParser::try_parse_from(["switcher", "completions", "zsh", "-f", "/tmp/out"])
            .expect("parsing");

        let SubCommand::Completions(completions) = parser.command.expect("subcommand");
        assert_eq!(Shell::Zsh, completions.shell);
        assert_eq!("/tmp/out", completions.file);
    }

    #[test]
    fn invalid_shell_is_rejected() {
        let err = SwParser::try_parse_from(["switcher", "completions", "nonsense"]).unwrap_err();

        assert_eq!(clap::error::ErrorKind::InvalidValue, err.kind());
    }

    #[test]
    fn completions_are_written_to_the_writer() {
        let SubCommand::Completions(completions) = parse(&["switcher", "completions", "bash"])
            .command
            .expect("subcommand");
        let mut out = Vec::new();

        completions.write_to(&mut out).expect("writing completions");

        let out = String::from_utf8(out).expect("completions are UTF-8");
        assert!(out.contains("_switcher"), "{out}");
    }

    #[test]
    fn completions_to_a_file_are_rejected() {
        let SubCommand::Completions(completions) =
            parse(&["switcher", "completions", "bash", "-f", "/tmp/out"])
                .command
                .expect("subcommand");
        let mut out = Vec::new();

        let err = completions
            .write_to(&mut out)
            .expect_err("writing to a file should fail");

        assert!(err.to_string().contains("currently not supported"));
        assert!(out.is_empty());
    }

    #[tokio::test]
    async fn execute_writes_completions() {
        let system = System::default();
        let github = Github::with_endpoint(&system, "http://127.0.0.1:1/graphql");

        execute(parse(&["switcher", "completions", "bash"]), &github)
            .await
            .expect("executing completions");
    }

    #[tokio::test]
    async fn execute_rejects_completions_to_a_file() {
        let system = System::default();
        let github = Github::with_endpoint(&system, "http://127.0.0.1:1/graphql");

        let err = execute(
            parse(&["switcher", "completions", "bash", "-f", "/tmp/out"]),
            &github,
        )
        .await
        .expect_err("writing to a file should fail");

        assert!(err.to_string().contains("currently not supported"));
    }

    #[tokio::test]
    async fn execute_reports_invalid_configurations() {
        let _lock = crate::test_support::EnvLock::acquire();
        let config_home = xdg_config_home("repo.owner = 42\nactivators.home_manager = \"yes\"\n");
        let config_dirs = tempfile::tempdir().expect("creating tempdir");

        let _config_home =
            crate::test_support::EnvGuard::set("XDG_CONFIG_HOME", config_home.path());
        let _config_dirs =
            crate::test_support::EnvGuard::set("XDG_CONFIG_DIRS", config_dirs.path());

        let system = System::default();
        let github = Github::with_endpoint(&system, "http://127.0.0.1:1/graphql");

        let err = execute(parse(&["switcher"]), &github)
            .await
            .expect_err("invalid configuration should be rejected");

        assert!(err.to_string().contains("home_manager"), "{err}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn execute_switches_the_configuration() {
        use std::{
            os::unix::process::ExitStatusExt, process::ExitStatus, sync::{Arc, Mutex}
        };

        let _lock = crate::test_support::EnvLock::acquire();
        let config_home =
            xdg_config_home("repo.owner = \"example\"\nrepo.repo = \"config\"\nrepo.branch = \"main\"\nactivators.nixos = false\n");
        let config_dirs = tempfile::tempdir().expect("creating tempdir");

        let _config_home =
            crate::test_support::EnvGuard::set("XDG_CONFIG_HOME", config_home.path());
        let _config_dirs =
            crate::test_support::EnvGuard::set("XDG_CONFIG_DIRS", config_dirs.path());

        let endpoint =
            crate::test_support::serve("200 OK", crate::test_support::COMMIT_RESPONSE).await;

        let recorder: Arc<Mutex<Vec<String>>> = Arc::default();

        let mut system = System::default();
        system
            .expect_get_gh_token()
            .returning(|| Ok("ghp_token".to_string()));
        system
            .expect_get_hostname()
            .returning(|| Ok("nixos".to_string()));
        system
            .expect_get_username()
            .returning(|| Ok("alice".to_string()));
        system
            .expect_get_tempfldr()
            .returning(|| Ok("/tmp/switcher-test".to_string()));
        system
            .expect_find_nom()
            .returning(|| Ok(Some("/bin/nom".to_string())));
        system
            .expect_find_gh()
            .returning(|| Ok(Some("/bin/gh".to_string())));
        system.expect_is_nixos().return_const(false);
        let rec = recorder.clone();
        system
            .expect_spawn_command()
            .times(3)
            .returning(move |cmd| {
                rec.lock().expect("lock poisoned").push(format!("{cmd:?}"));
                Ok(ExitStatus::from_raw(0))
            });

        let github = Github::with_endpoint(&system, &endpoint);

        execute(parse(&["switcher"]), &github)
            .await
            .expect("executing switcher");

        let commands = recorder.lock().expect("lock poisoned");
        assert_eq!(3, commands.len(), "{commands:#?}");
        assert!(commands[0].contains("nom"), "{commands:#?}");
        assert!(
            commands[0].contains("github:example/config?ref=0123456789abcdef"),
            "{commands:#?}"
        );
        assert!(commands[1].contains("home-manager"), "{commands:#?}");
        assert!(commands[2].contains("rm"), "{commands:#?}");
    }

    fn xdg_config_home(config: &str) -> tempfile::TempDir {
        let config_home = tempfile::tempdir().expect("creating tempdir");
        let app_dir = config_home.path().join("switcher");
        std::fs::create_dir(&app_dir).expect("creating app config dir");
        std::fs::write(app_dir.join("config.toml"), config).expect("writing config file");
        config_home
    }
}
