use std::fmt::Debug;

use eyre::{eyre, Result};
use graphql_client::{reqwest::post_graphql, GraphQLQuery};
use reqwest::Client;
use tracing::instrument;

use crate::provider::github::{
    latest_commit::latest_commit::{
        LatestCommitRepositoryRefTarget::Commit, LatestCommitRepositoryRefTargetOnCommit as TargetOnCommit
    }, GitObjectID
};

#[derive(GraphQLQuery)]
#[graphql(
    query_path = "src/provider/github/get_commit_sha.graphql",
    schema_path = "src/provider/github/schema_gh.graphql",
    response_derives = "Debug",
    fragments_other_variant = "true"
)]
pub(crate) struct LatestCommit;

type ResponseData = <LatestCommit as GraphQLQuery>::ResponseData;

#[instrument(skip(client))]
pub(super) async fn get_commit_sha<S1, S2, S3>(
    client: &Client,
    endpoint: &str,
    repo: S1,
    owner: S2,
    branch: S3,
) -> Result<String>
where
    S1: AsRef<str> + Debug,
    S2: AsRef<str> + Debug,
    S3: AsRef<str> + Debug,
{
    let variables = latest_commit::Variables {
        repo: repo.as_ref().into(),
        owner: owner.as_ref().into(),
        branch: branch.as_ref().into(),
    };

    let data = post_graphql::<LatestCommit, _>(client, endpoint, variables)
        .await?
        .data;

    parse_commit_sha(data)
}

fn parse_commit_sha(data: Option<ResponseData>) -> Result<String> {
    let ref_ = data
        .ok_or_else(|| eyre!("missing in response: data"))?
        .repository
        .ok_or_else(|| eyre!("missing in response: repository"))?
        .ref_
        .ok_or_else(|| eyre!("missing in response: ref"))?;

    let id = ref_.id;

    let target = ref_
        .target
        .ok_or_else(|| eyre!("missing in response: target"))?;

    if let Commit(TargetOnCommit { oid }) = target {
        tracing::debug!(%id, sha1 = oid, "Found commit SHA1");
        Ok(oid)
    } else {
        Err(eyre!("Not a commit: {:?} for id {}", target, id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response_with_commit() -> ResponseData {
        serde_json::from_str(
            r#"{
                "repository": {
                    "ref": {
                        "id": "ref-1",
                        "target": { "__typename": "Commit", "oid": "0123456789abcdef" }
                    }
                }
            }"#,
        )
        .expect("deserializing response")
    }

    #[test]
    fn parse_succeeds_for_a_commit() {
        let sha = parse_commit_sha(Some(response_with_commit())).expect("parsing commit");

        assert_eq!("0123456789abcdef", sha);
    }

    #[test]
    fn parse_errors_without_data() {
        let err = parse_commit_sha(None).expect_err("parsing should fail");

        assert!(err.to_string().contains("missing in response: data"));
    }

    #[test]
    fn parse_errors_without_repository() {
        let data = serde_json::from_str(r#"{"repository": null}"#).expect("deserializing response");
        let err = parse_commit_sha(Some(data)).expect_err("parsing should fail");

        assert!(err.to_string().contains("missing in response: repository"));
    }

    #[test]
    fn parse_errors_without_ref() {
        let data = serde_json::from_str(r#"{"repository": {"ref": null}}"#)
            .expect("deserializing response");
        let err = parse_commit_sha(Some(data)).expect_err("parsing should fail");

        assert!(err.to_string().contains("missing in response: ref"));
    }

    #[test]
    fn parse_errors_without_target() {
        let data =
            serde_json::from_str(r#"{"repository": {"ref": {"id": "ref-1", "target": null}}}"#)
                .expect("deserializing response");
        let err = parse_commit_sha(Some(data)).expect_err("parsing should fail");

        assert!(err.to_string().contains("missing in response: target"));
    }

    #[test]
    fn parse_errors_for_non_commit_targets() {
        let data = serde_json::from_str(
            r#"{
                "repository": {
                    "ref": {
                        "id": "ref-1",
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
