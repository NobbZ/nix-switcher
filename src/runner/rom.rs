use std::path::Path;

use eyre::{ensure, Context, Result};
use mockall_double::double;
use tokio::process::Command;

#[double]
use crate::system::System;
use crate::{
    config::Config, runner::{build_args, BuildArgs, Runner}
};

pub struct Rom {
    args: BuildArgs,
}

impl Rom {
    pub(crate) async fn from_config(
        system: &System,
        config: &Config,
        nixos_config: Option<&str>,
        home_config: &str,
        out_link: &Path,
    ) -> Result<Self> {
        ensure!(
            system
                .find_rom()
                .await
                .wrap_err("searching for `rom`")?
                .is_some(),
            "No `rom` executable found in PATH"
        );

        Ok(Self {
            args: build_args(config, nixos_config, home_config, out_link)?,
        })
    }
}

impl Runner for Rom {
    fn command(&self) -> Command {
        let mut command = Command::new("rom");
        // `rom` takes installables as its own positional arguments and
        // everything after `--` as flags for the wrapped Nix invocation.
        command
            .arg("build")
            .args(&self.args.targets)
            .arg("--")
            .args(&self.args.flags);
        command
    }
}
