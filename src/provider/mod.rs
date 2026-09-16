use eyre::{eyre, Context, Result};
use tracing::instrument;
use url::Url;

pub mod github;

#[instrument]
#[allow(dead_code)]
pub async fn retrieve_commit_identifier(url: &Url) -> Result<String> {
    let provider = url.scheme();

    match provider {
        "github" => get_github_sha1(url).await,
        _ => unimplemented!("There is no support for {}", provider),
    }
}

#[instrument]
#[allow(dead_code)]
async fn get_github_sha1(url: &Url) -> Result<String> {
    // TODO: also treat `rev` in the query string properly
    let (owner, repo, branch) =
        parse_github_url(url).ok_or_else(|| eyre!("invalid GitHub URL: {url}"))?;

    github::get_latest_commit(owner, repo, Some(branch))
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
}
