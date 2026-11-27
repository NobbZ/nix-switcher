use eyre::{eyre, Context, Result};
use tracing::instrument;
use url::Url;

use crate::provider::github::Github;

pub mod github;

#[instrument(skip(github))]
#[allow(dead_code)]
pub async fn retrieve_commit_identifier(github: &Github<'_>, url: &Url) -> Result<String> {
    let provider = url.scheme();

    match provider {
        "github" => get_github_sha1(github, url).await,
        _ => unimplemented!("There is no support for {}", provider),
    }
}

#[instrument(skip(github))]
#[allow(dead_code)]
async fn get_github_sha1(github: &Github<'_>, url: &Url) -> Result<String> {
    // TODO: also treat `rev` in the query string properly
    let (owner, repo, branch) =
        parse_github_url(url).ok_or_else(|| eyre!("invalid GitHub URL: {url}"))?;

    github
        .latest_commit(owner, repo, Some(branch))
        .await
        .wrap_err("retrieving latest commit rev")
}

fn parse_github_url(url: &Url) -> Option<(String, String, String)> {
    let mut segments = url.path().split('/');

    let owner = segments.next()?.to_string();
    let repo = segments.next()?;

    if owner.is_empty() || repo.is_empty() {
        return None;
    }

    let branch = segments.collect::<Vec<_>>().join("/");
    let branch = if branch.is_empty() { "main".to_string() } else { branch };

    Some((owner, repo.to_string(), branch))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{serve, system_with_token, COMMIT_RESPONSE};

    fn url(s: &str) -> Url {
        Url::parse(s).expect("parsing URL")
    }

    #[test]
    fn plain_owner_repo_defaults_to_main_branch() {
        let parsed = parse_github_url(&url("github:example/config")).expect("parsing github url");

        assert_eq!(
            (
                "example".to_string(),
                "config".to_string(),
                "main".to_string()
            ),
            parsed
        );
    }

    #[test]
    fn branch_is_taken_from_the_path() {
        let parsed =
            parse_github_url(&url("github:example/config/main")).expect("parsing github url");

        assert_eq!(
            (
                "example".to_string(),
                "config".to_string(),
                "main".to_string()
            ),
            parsed
        );
    }

    #[test]
    fn nested_branches_are_joined() {
        let parsed =
            parse_github_url(&url("github:example/config/feat/x/y")).expect("parsing github url");

        assert_eq!(
            (
                "example".to_string(),
                "config".to_string(),
                "feat/x/y".to_string()
            ),
            parsed
        );
    }

    #[test]
    fn empty_path_is_rejected() {
        assert_eq!(None, parse_github_url(&url("github:")));
    }

    #[test]
    fn malformed_url_without_owner_is_rejected() {
        assert_eq!(None, parse_github_url(&url("github://example/config")));
    }

    #[test]
    fn url_without_repo_is_rejected() {
        assert_eq!(None, parse_github_url(&url("github:example")));
    }

    #[tokio::test]
    async fn invalid_github_url_errors_before_requesting() {
        let system = system_with_token("token");
        let github = Github::with_endpoint(&system, "http://127.0.0.1:1/graphql");

        let err = get_github_sha1(&github, &url("github:"))
            .await
            .expect_err("invalid URL should be rejected");

        assert!(err.to_string().contains("invalid GitHub URL"));
    }

    #[tokio::test]
    async fn commit_identifier_is_retrieved_for_github_urls() {
        let endpoint = serve("200 OK", COMMIT_RESPONSE).await;
        let system = system_with_token("token");
        let github = Github::with_endpoint(&system, &endpoint);

        let sha = retrieve_commit_identifier(&github, &url("github:example/config/main"))
            .await
            .expect("retrieving commit identifier");

        assert_eq!("0123456789abcdef", sha);
    }

    #[tokio::test]
    #[should_panic(expected = "There is no support for https")]
    async fn unsupported_provider_panics() {
        let system = system_with_token("token");
        let github = Github::with_endpoint(&system, "http://127.0.0.1:1/graphql");

        retrieve_commit_identifier(&github, &url("https://example.com/example/config"))
            .await
            .expect("unreachable");
    }
}
