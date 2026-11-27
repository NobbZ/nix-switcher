use std::fmt::Debug;

use eyre::Result;
use mockall_double::double;
use reqwest::{
    header::{HeaderMap, HeaderValue}, Client
};
use tracing::instrument;

#[double]
use crate::system::System;

const DEFAULT_ENDPOINT: &str = "https://api.github.com/graphql";

type GitObjectID = String;

mod latest_commit;
mod latest_commit_default_branch;

/// Client for the GitHub GraphQL API.
///
/// Bundling the endpoint with the [`System`] allows tests to talk to a local
/// server while using a mocked `gh` CLI.
pub struct Github<'a> {
    system: &'a System,
    endpoint: &'a str,
}

impl<'a> Github<'a> {
    /// Creates a client that talks to the public GitHub API.
    pub fn new(system: &'a System) -> Self {
        Github {
            system,
            endpoint: DEFAULT_ENDPOINT,
        }
    }

    /// Creates a client for an alternative endpoint.
    #[cfg(test)]
    pub(crate) fn with_endpoint(system: &'a System, endpoint: &'a str) -> Self {
        Github { system, endpoint }
    }

    /// The [`System`] this client retrieves its credentials from.
    pub fn system(&self) -> &'a System {
        self.system
    }

    /// Retrieves the SHA1 of the latest commit of `owner/repo` on `branch`.
    ///
    /// Without a `branch` the default branch of the repository is used.
    ///
    /// # Errors
    ///
    /// Returns an error if the `gh` token can not be retrieved, the request
    /// fails or the response does not contain a commit.
    #[instrument(skip(self))]
    pub async fn latest_commit<S1, S2, S3>(
        &self,
        owner: S1,
        repo: S2,
        branch: Option<S3>,
    ) -> Result<String>
    where
        S1: AsRef<str> + Debug,
        S2: AsRef<str> + Debug,
        S3: AsRef<str> + Debug,
    {
        let token = self.system.get_gh_token().await?;
        let client = build_client(&token)?;

        request_latest_commit(
            &client,
            self.endpoint,
            owner.as_ref(),
            repo.as_ref(),
            branch.as_ref().map(AsRef::as_ref),
        )
        .await
    }
}

fn build_client(token: &str) -> Result<Client> {
    let mut headers = HeaderMap::new();
    headers.insert(
        "Authorization",
        HeaderValue::from_str(&format!("bearer {token}"))?,
    );

    Ok(Client::builder()
        .user_agent("nobbz switcher/0.0")
        .default_headers(headers)
        .build()?)
}

async fn request_latest_commit(
    client: &Client,
    endpoint: &str,
    owner: &str,
    repo: &str,
    branch: Option<&str>,
) -> Result<String> {
    match branch {
        Some(branch) => latest_commit::get_commit_sha(client, endpoint, repo, owner, branch).await,
        None => latest_commit_default_branch::get_commit_sha(client, endpoint, repo, owner).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{serve, system_with_token, COMMIT_RESPONSE, NON_COMMIT_RESPONSE};

    #[test]
    fn invalid_tokens_are_rejected() {
        assert!(build_client("invalid\n token").is_err());
    }

    #[test]
    fn clients_default_to_the_github_api() {
        let system = system_with_token("token");

        let github = Github::new(&system);

        assert_eq!(DEFAULT_ENDPOINT, github.endpoint);
        assert!(std::ptr::eq(&system, github.system()));
    }

    #[tokio::test]
    async fn latest_commit_for_a_branch_is_parsed() {
        let endpoint = serve("200 OK", COMMIT_RESPONSE).await;
        let system = system_with_token("token");
        let github = Github::with_endpoint(&system, &endpoint);

        let sha = github
            .latest_commit("owner", "repo", Some("main"))
            .await
            .expect("requesting latest commit");

        assert_eq!("0123456789abcdef", sha);
    }

    #[tokio::test]
    async fn latest_commit_for_the_default_branch_is_parsed() {
        let endpoint = serve("200 OK", COMMIT_RESPONSE).await;
        let system = system_with_token("token");
        let github = Github::with_endpoint(&system, &endpoint);

        let sha = github
            .latest_commit("owner", "repo", None::<&str>)
            .await
            .expect("requesting latest commit");

        assert_eq!("0123456789abcdef", sha);
    }

    #[tokio::test]
    async fn http_errors_are_reported() {
        let endpoint = serve("500 Internal Server Error", "{}").await;
        let system = system_with_token("token");
        let github = Github::with_endpoint(&system, &endpoint);

        let err = github
            .latest_commit("owner", "repo", None::<&str>)
            .await
            .expect_err("request should fail");

        assert!(!err.to_string().is_empty());
    }

    #[tokio::test]
    async fn missing_data_is_reported() {
        let endpoint = serve("200 OK", r#"{"data":null}"#).await;
        let system = system_with_token("token");
        let github = Github::with_endpoint(&system, &endpoint);

        let err = github
            .latest_commit("owner", "repo", Some("main"))
            .await
            .expect_err("request should fail");

        assert!(err.to_string().contains("missing in response"));
    }

    #[tokio::test]
    async fn non_commit_targets_are_reported() {
        let endpoint = serve("200 OK", NON_COMMIT_RESPONSE).await;
        let system = system_with_token("token");
        let github = Github::with_endpoint(&system, &endpoint);

        let err = github
            .latest_commit("owner", "repo", Some("main"))
            .await
            .expect_err("request should fail");

        assert!(err.to_string().contains("Not a commit"));
    }
}
