use std::process::Command;

fn switcher() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switcher"))
}

#[test]
fn completions_are_written_to_stdout() {
    let out = switcher()
        .args(["completions", "bash"])
        .output()
        .expect("running switcher");

    assert!(out.status.success(), "{out:?}");

    let stdout = String::from_utf8(out.stdout).expect("stdout is UTF-8");
    assert!(stdout.contains("_switcher"), "{stdout}");
}

#[test]
fn completions_to_a_file_are_rejected() {
    let dir = tempfile::tempdir().expect("creating tempdir");
    let file = dir.path().join("completions.bash");

    let out = switcher()
        .args(["completions", "bash", "-f"])
        .arg(&file)
        .output()
        .expect("running switcher");

    assert!(!out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("currently not supported"), "{stderr}");
    assert!(!file.exists());
}

#[test]
fn version_is_reported() {
    let out = switcher()
        .arg("--version")
        .output()
        .expect("running switcher");

    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8(out.stdout).expect("stdout is UTF-8");
    assert_eq!(format!("switcher {}\n", env!("SWITCHER_VERSION")), stdout);
}

#[test]
fn help_is_available() {
    let out = switcher().arg("--help").output().expect("running switcher");

    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8(out.stdout).expect("stdout is UTF-8");
    assert!(stdout.contains("completions"), "{stdout}");
}
