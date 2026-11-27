use std::fmt::Debug;

use eyre::{eyre, Result};
use graphql_client::{reqwest::post_graphql, GraphQLQuery};
use reqwest::Client;

use crate::provider::github::{
    latest_commit_default_branch::latest_commit_default_branch::{
        LatestCommitDefaultBranchRepositoryDefaultBranchRefTarget::Commit, LatestCommitDefaultBranchRepositoryDefaultBranchRefTargetOnCommit as TargetOnCommit
    }, GitObjectID
};

#[derive(GraphQLQuery)]
#[graphql(
    query_path = "src/provider/github/get_commit_sha_default_branch.graphql",
    schema_path = "src/provider/github/schema_gh.graphql",
    response_derives = "Debug",
    fragments_other_variant = "true"
)]
pub(crate) struct LatestCommitDefaultBranch;

type ResponseData = <LatestCommitDefaultBranch as GraphQLQuery>::ResponseData;

pub(super) async fn get_commit_sha<S1, S2>(
    client: &Client,
    endpoint: &str,
    repo: S1,
    owner: S2,
) -> Result<String>
where
    S1: AsRef<str> + Debug,
    S2: AsRef<str> + Debug,
{
    let variables = latest_commit_default_branch::Variables {
        repo: repo.as_ref().into(),
        owner: owner.as_ref().into(),
    };

    let data = post_graphql::<LatestCommitDefaultBranch, _>(client, endpoint, variables)
        .await?
        .data;

    parse_commit_sha(data)
}

fn parse_commit_sha(data: Option<ResponseData>) -> Result<String> {
    let default_branch_ref = data
        .ok_or_else(|| eyre!("missing in response: data"))?
        .repository
        .ok_or_else(|| eyre!("missing in response: repository"))?
        .default_branch_ref
        .ok_or_else(|| eyre!("missing in response: ref"))?;

    let id = default_branch_ref.id;

    let name = default_branch_ref.name;

    let target = default_branch_ref
        .target
        .ok_or_else(|| eyre!("missing in response: target"))?;

    if let Commit(TargetOnCommit { oid }) = target {
        tracing::debug!(%id, branch = name, sha1 = oid, "Found commit SHA1");
        Ok(oid)
    } else {
        Err(eyre!("Not a commit: {:?}", target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_succeeds_for_a_commit() {
        let data: ResponseData = serde_json::from_str(
            r#"{
                "repository": {
                    "defaultBranchRef": {
                        "id": "ref-1",
                        "name": "main",
                        "target": { "__typename": "Commit", "oid": "0123456789abcdef" }
                    }
                }
            }"#,
        )
        .expect("deserializing response");

        let sha = parse_commit_sha(Some(data)).expect("parsing commit");

        assert_eq!("0123456789abcdef", sha);
    }

    #[test]
    fn parse_errors_without_data() {
        let err = parse_commit_sha(None).expect_err("parsing should fail");

        assert!(err.to_string().contains("missing in response: data"));
    }

    #[test]
    fn parse_errors_without_repository() {
        let data: ResponseData =
            serde_json::from_str(r#"{"repository": null}"#).expect("deserializing response");
        let err = parse_commit_sha(Some(data)).expect_err("parsing should fail");

        assert!(err.to_string().contains("missing in response: repository"));
    }

    #[test]
    fn parse_errors_without_ref() {
        let data: ResponseData =
            serde_json::from_str(r#"{"repository": {"defaultBranchRef": null}}"#)
                .expect("deserializing response");
        let err = parse_commit_sha(Some(data)).expect_err("parsing should fail");

        assert!(err.to_string().contains("missing in response: ref"));
    }

    #[test]
    fn parse_errors_without_target() {
        let data: ResponseData = serde_json::from_str(
            r#"{"repository": {"defaultBranchRef": {"id": "ref-1", "name": "main", "target": null}}}"#,
        )
        .expect("deserializing response");
        let err = parse_commit_sha(Some(data)).expect_err("parsing should fail");

        assert!(err.to_string().contains("missing in response: target"));
    }

    #[test]
    fn parse_errors_for_non_commit_targets() {
        let data: ResponseData = serde_json::from_str(
            r#"{
                "repository": {
                    "defaultBranchRef": {
                        "id": "ref-1",
                        "name": "main",
                        "target": { "__typename": "Tag" }
                    }
                }
            }"#,
        )
        .expect("deserializing response");
        let err = parse_commit_sha(Some(data)).expect_err("parsing should fail");

        assert!(err.to_string().contains("Not a commit"));
    }
}
