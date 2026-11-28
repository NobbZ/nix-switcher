use std::{env, process::Command};

const SHORT_SHA_LENGTH: usize = 10;

fn main() {
    println!("cargo:rerun-if-env-changed=SWITCHER_VERSION");

    let version = match env::var("SWITCHER_VERSION") {
        Ok(version) => validate_version(version, "SWITCHER_VERSION"),
        Err(_) => {
            let crate_version = env::var("CARGO_PKG_VERSION")
                .expect("Cargo always sets CARGO_PKG_VERSION for build scripts");
            let crate_version = validate_version(crate_version, "CARGO_PKG_VERSION");
            let suffix = commit_sha().unwrap_or_else(|| "unknown".to_owned());

            validate_version(format!("{crate_version}-{suffix}"), "generated version")
        }
    };

    println!("cargo:rustc-env=SWITCHER_VERSION={version}");
}

fn validate_version(version: String, source: &str) -> String {
    semver::Version::parse(&version)
        .unwrap_or_else(|error| panic!("{source} `{version}` is not valid SemVer: {error}"));

    version
}

fn commit_sha() -> Option<String> {
    jj_commit_id()
        .or_else(git_commit_id)
        .and_then(|sha| short_sha(&sha))
}

fn jj_commit_id() -> Option<String> {
    command_output("jj", &["log", "-r", "@", "--no-graph", "-T", "commit_id"])
}

fn git_commit_id() -> Option<String> {
    command_output("git", &["rev-parse", "HEAD"])
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;

    if !output.status.success() {
        return None;
    }

    String::from_utf8(output.stdout).ok()
}

fn short_sha(sha: &str) -> Option<String> {
    let short: String = sha.trim().chars().take(SHORT_SHA_LENGTH).collect();

    (short.len() == SHORT_SHA_LENGTH && short.chars().all(|c| c.is_ascii_hexdigit()))
        .then_some(short)
}
