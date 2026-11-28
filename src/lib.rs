use eyre::Report;
use mockall_double::double;
use tracing::instrument;

use crate::provider::github::Github;
#[double]
use crate::system::System;

/// The version reported by the application.
pub const VERSION: &str = env!("SWITCHER_VERSION");

pub mod config;
pub mod interface;
pub mod provider;
pub mod run;
pub mod runner;
pub mod system;

#[cfg(test)]
mod test_support;

/// Retrieves the SHA1 of the latest commit on the configured branch.
///
/// # Errors
///
/// Returns an `Err` if the latest commits SHA couldn't be retrieved.
#[instrument(skip(github))]
pub async fn retrieve_sha(
    github: &Github<'_>,
    owner: &str,
    repo: &str,
    branch: &str,
) -> Result<String, Report> {
    github.latest_commit(owner, repo, Some(branch)).await
}

#[instrument(skip(system))]
pub async fn format_nixos_config<S1, S2>(
    system: &System,
    flake_url: S1,
    hostname: S2,
) -> Option<String>
where
    S1: std::fmt::Display + std::fmt::Debug,
    S2: std::fmt::Display + std::fmt::Debug,
{
    if !system.is_nixos().await {
        return None;
    };

    Some(format!(
        "{flake_url}#nixosConfigurations.{hostname}.config.system.build.toplevel"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{serve, system_with_token, COMMIT_RESPONSE};

    #[tokio::test]
    async fn regular_linux_doesnt_get_a_toplevel() {
        let mut mock_system = System::default();

        mock_system.expect_is_nixos().return_const(false);

        let result = format_nixos_config(&mock_system, "github:example/config", "nixos").await;

        assert_eq!(None, result);
    }

    #[tokio::test]
    async fn nixos_does_get_a_toplevel() {
        let mut mock_system = System::default();

        mock_system.expect_is_nixos().return_const(true);

        let result = format_nixos_config(&mock_system, "github:example/config", "nixos").await;

        assert_eq!(
            Some(
                "github:example/config#nixosConfigurations.nixos.config.system.build.toplevel"
                    .to_string()
            ),
            result
        );
    }

    #[tokio::test]
    async fn retrieve_sha_uses_the_github_client() {
        let endpoint = serve("200 OK", COMMIT_RESPONSE).await;
        let system = system_with_token("token");
        let github = Github::with_endpoint(&system, &endpoint);

        let sha = retrieve_sha(&github, "example", "config", "main")
            .await
            .expect("retrieving sha1");

        assert_eq!("0123456789abcdef", sha);
    }
}
