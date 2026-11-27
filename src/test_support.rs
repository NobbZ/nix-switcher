//! Helpers shared between unit tests.
//!
//! Some tests need to modify process wide environment variables. All of them
//! must acquire the [`EnvLock`] first to avoid interfering with each other,
//! because `cargo test` runs tests in parallel threads by default.

use std::{
    env, ffi::{OsStr, OsString}, sync::{Mutex, MutexGuard}
};

use mockall_double::double;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener
};

#[double]
use crate::system::System;

static ENV_LOCK: Mutex<()> = Mutex::new(());

/// A canned GitHub response containing a commit.
pub const COMMIT_RESPONSE: &str = r#"{
    "data": {
        "repository": {
            "ref": {
                "id": "ref-1",
                "target": { "__typename": "Commit", "oid": "0123456789abcdef" }
            },
            "defaultBranchRef": {
                "id": "ref-1",
                "name": "main",
                "target": { "__typename": "Commit", "oid": "0123456789abcdef" }
            }
        }
    }
}"#;

/// A canned GitHub response whose target is not a commit.
pub const NON_COMMIT_RESPONSE: &str = r#"{
    "data": {
        "repository": {
            "ref": {
                "id": "ref-1",
                "target": { "__typename": "Tag" }
            }
        }
    }
}"#;

/// Serialises tests that modify environment variables.
pub struct EnvLock {
    _guard: MutexGuard<'static, ()>,
}

impl EnvLock {
    pub fn acquire() -> Self {
        EnvLock {
            _guard: ENV_LOCK.lock().unwrap_or_else(|err| err.into_inner()),
        }
    }
}

/// Sets an environment variable and restores its previous value on drop.
pub struct EnvGuard {
    key: &'static str,
    old: Option<OsString>,
}

impl EnvGuard {
    pub fn set(key: &'static str, value: impl AsRef<OsStr>) -> Self {
        let old = env::var_os(key);
        env::set_var(key, value);
        EnvGuard { key, old }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match &self.old {
            Some(value) => env::set_var(self.key, value),
            None => env::remove_var(self.key),
        }
    }
}

/// A [`System`] mock that pretends to have a valid `gh` token.
pub fn system_with_token(token: &'static str) -> System {
    let mut system = System::default();
    system
        .expect_get_gh_token()
        .returning(move || Ok(token.to_string()));
    system
}

/// Serves a single HTTP response and returns the endpoint to query.
pub async fn serve(status: &'static str, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("binding test server");
    let addr = listener.local_addr().expect("reading local address");

    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accepting request");

        let mut request = [0u8; 1024];
        let _ = socket.read(&mut request).await.expect("reading request");

        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        socket
            .write_all(response.as_bytes())
            .await
            .expect("writing response");
        socket.shutdown().await.expect("shutting down");

        // Drain the remaining request to avoid a connection reset.
        while let Ok(read) = socket.read(&mut request).await {
            if read == 0 {
                break;
            }
        }
    });

    format!("http://{addr}/graphql")
}
