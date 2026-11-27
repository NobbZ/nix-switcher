use std::{io::Error as IoError, path::Path, process::ExitStatus, str::Utf8Error};

use mockall::automock;
use thiserror::Error;
use tokio::process::Command;
use tracing::instrument;

#[derive(Default)]
pub struct System {}

#[derive(Error, Debug)]
pub enum SystemError {
    #[error("Can not retrieve the hostname")]
    HostnameError(#[source] Box<SystemError>),
    #[error("Can not run command `{:?}`", .0)]
    CommandError(String, #[source] IoError),
    #[error("Can not convert input to UTF-8: {:?}", .0)]
    StringConversionError(Vec<u8>, #[source] Utf8Error),
    #[error("Can not create temporary folder")]
    MkTempError(#[source] Box<SystemError>),
    #[error("Can not retrieve username")]
    UsernameError(#[source] Box<SystemError>),
}

#[automock]
impl System {
    /// Retrieves the current hosts hostname.
    ///
    /// # Errors
    ///
    /// Returns a `SystemError::HostnameError` if the hostname couldn't be
    /// retrieved.
    #[instrument(skip(self))]
    pub async fn get_hostname(&self) -> Result<String, SystemError> {
        self.get_command_out(Command::new("hostname").arg("-s"))
            .await
            .map_err(|err| SystemError::HostnameError(Box::new(err)))
    }

    /// Retrieves the current users username.
    ///
    /// # Errors
    ///
    /// Returns a `SystemError::UsernameError` if the username couldn't be
    /// retrieved.
    #[instrument(skip(self))]
    pub async fn get_username(&self) -> Result<String, SystemError> {
        self.get_command_out(&mut Command::new("whoami"))
            .await
            .map_err(|err| SystemError::UsernameError(Box::new(err)))
    }

    /// Creates a temporary folder and returns its location in the file system as a `String`.
    ///
    /// # Errors
    ///
    /// Returns a `SystemError::MkTempError` if the temporary folder couldn't be
    /// created.
    #[instrument(skip(self))]
    pub async fn get_tempfldr(&self) -> Result<String, SystemError> {
        self.get_command_out(Command::new("mktemp").arg("-d"))
            .await
            .map_err(|err| SystemError::MkTempError(Box::new(err)))
    }

    /// Runs an arbitrary command and returns the output as a `String`.
    ///
    /// # Errors
    ///
    /// Returns one of the following errors:
    ///
    /// - `SystemError::CommandError` if there have been troubles running `cmd`
    /// - `SystemError::StringConversionError` if there have been troubles converting the output to
    ///    UTF-8
    #[instrument(skip(self))]
    pub async fn get_command_out(&self, cmd: &mut Command) -> Result<String, SystemError> {
        cmd.output()
            .await
            .map_err(|err| SystemError::CommandError(format!("{cmd:?}"), err))
            .map(|out| out.stdout)
            .and_then(|out| {
                std::str::from_utf8(&out)
                    .map_err(|err| SystemError::StringConversionError(out.clone(), err))
                    .map(|s| s.trim().into())
            })
    }

    /// Searches for a given program in the `PATH` variable.
    #[instrument(skip(self))]
    pub async fn which(&self, prg: &str) -> Result<Option<String>, SystemError> {
        self.get_command_out(Command::new("which").arg(prg))
            .await
            .map(|s| (!s.is_empty()).then_some(s))
    }

    /// Tries to find the `nom` executable
    pub async fn find_nom(&self) -> Result<Option<String>, SystemError> {
        self.which("nom").await
    }

    /// Tries to find the `rom` executable
    pub async fn find_rom(&self) -> Result<Option<String>, SystemError> {
        self.which("rom").await
    }

    /// Tries to find the `gh` executable
    pub async fn find_gh(&self) -> Result<Option<String>, SystemError> {
        self.which("gh").await
    }

    /// Retrieves the token of the `gh` CLI.
    ///
    /// # Errors
    ///
    /// Returns a `SystemError::CommandError` if the `gh` CLI could not be run
    /// and a `SystemError::StringConversionError` if its output is not valid
    /// UTF-8.
    #[instrument(skip(self))]
    pub async fn get_gh_token(&self) -> Result<String, SystemError> {
        self.get_command_out(Command::new("gh").args(["auth", "token"]))
            .await
    }

    #[instrument(skip(self))]
    pub async fn is_nixos(&self) -> bool {
        Path::new("/etc/NIXOS").exists()
    }

    pub async fn spawn_command(&self, cmd: &mut Command) -> Result<ExitStatus, SystemError> {
        cmd.spawn()
            .map_err(|err| SystemError::CommandError(format!("{cmd:?}"), err))?
            .wait()
            .await
            .map_err(|err| SystemError::CommandError(format!("{cmd:?}"), err))
    }
}

#[cfg(test)]
mod tests {
    use mockall_double::double;

    #[double]
    use super::System;

    #[tokio::test]
    async fn this_test_only_verifies_that_i_semi_understood_mockall() {
        let mut mock = System::default();

        mock.expect_get_hostname()
            .returning(|| Ok("nixos".to_string()));

        assert_eq!("nixos", mock.get_hostname().await.unwrap());
    }
}

#[cfg(test)]
mod real_system {
    use tokio::process::Command;

    use super::*;

    #[tokio::test]
    async fn get_command_out_returns_trimmed_stdout() {
        let system = System::default();
        let mut cmd = Command::new("printf");
        cmd.arg("hello\n");

        let out = system.get_command_out(&mut cmd).await;

        assert_eq!("hello", out.expect("getting command output"));
    }

    #[tokio::test]
    async fn get_command_out_accepts_no_input() {
        let system = System::default();
        let mut cmd = Command::new("true");

        let out = system.get_command_out(&mut cmd).await;

        assert_eq!("", out.expect("getting command output"));
    }

    #[tokio::test]
    async fn get_command_out_errors_on_missing_command() {
        let system = System::default();
        let mut cmd = Command::new("definitely-no-such-command");

        let out = system.get_command_out(&mut cmd).await;

        assert!(matches!(out, Err(SystemError::CommandError(..))));
    }

    #[tokio::test]
    async fn get_command_out_errors_on_non_utf8_output() {
        let system = System::default();
        let mut cmd = Command::new("printf");
        cmd.arg("\\xff");

        let out = system.get_command_out(&mut cmd).await;

        assert!(matches!(out, Err(SystemError::StringConversionError(..))));
    }

    #[tokio::test]
    async fn which_finds_programs_in_path() {
        let system = System::default();

        let out = system.which("sh").await.expect("running which");

        assert!(out.is_some());
    }

    #[tokio::test]
    async fn which_returns_none_for_unknown_programs() {
        let system = System::default();

        let out = system
            .which("definitely-no-such-command")
            .await
            .expect("running which");

        assert!(out.is_none());
    }

    #[tokio::test]
    async fn get_hostname_returns_the_hostname() {
        let system = System::default();

        let out = system.get_hostname().await.expect("getting hostname");

        assert!(!out.is_empty(), "hostname must not be empty");
    }

    #[tokio::test]
    async fn get_username_returns_the_username() {
        let system = System::default();

        let out = system.get_username().await.expect("getting username");

        assert!(!out.is_empty(), "username must not be empty");
    }

    #[tokio::test]
    async fn get_tempfldr_creates_a_directory() {
        let system = System::default();

        let out = system.get_tempfldr().await.expect("creating temp folder");

        let path = Path::new(&out);
        assert!(path.is_dir(), "{path:?} should be a directory");

        std::fs::remove_dir_all(path).expect("cleaning up temp folder");
    }

    #[tokio::test]
    async fn find_nom_and_gh_return_a_result() {
        let system = System::default();

        system.find_nom().await.expect("looking for nom");
        system.find_gh().await.expect("looking for gh");
    }

    #[tokio::test]
    async fn get_gh_token_uses_the_gh_cli() {
        let system = System::default();

        let has_gh = system.which("gh").await.expect("looking for gh").is_some();
        let token = system.get_gh_token().await;

        // Without an authenticated `gh` the token is empty, but retrieving it
        // must not fail.
        if has_gh {
            assert!(token.is_ok(), "{token:?}");
        } else {
            assert!(matches!(token, Err(SystemError::CommandError(..))));
        }
    }

    #[tokio::test]
    async fn is_nixos_matches_the_marker_file() {
        let system = System::default();

        let result = system.is_nixos().await;

        assert_eq!(Path::new("/etc/NIXOS").exists(), result);
    }

    #[tokio::test]
    async fn spawn_command_runs_and_waits() {
        let system = System::default();
        let mut cmd = Command::new("true");

        let status = system.spawn_command(&mut cmd).await.expect("spawning");

        assert!(status.success());
    }

    #[tokio::test]
    async fn spawn_command_reports_missing_commands() {
        let system = System::default();
        let mut cmd = Command::new("definitely-no-such-command");

        let out = system.spawn_command(&mut cmd).await;

        assert!(matches!(out, Err(SystemError::CommandError(..))));
    }
}
