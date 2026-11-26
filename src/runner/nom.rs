use std::path::Path;

use eyre::{ensure, Context, Result};
use mockall_double::double;
use tokio::process::Command;

#[double]
use crate::system::System;
use crate::{
    config::Config, runner::{build_args, BuildArgs, Runner}
};

pub struct Nom {
    args: BuildArgs,
}

impl Nom {
    pub(crate) async fn from_config(
        system: &System,
        config: &Config,
        nixos_config: Option<&str>,
        home_config: &str,
        out_link: &Path,
    ) -> Result<Self> {
        ensure!(
            system
                .find_nom()
                .await
                .wrap_err("searching for `nom`")?
                .is_some(),
            "No `nom` executable found in PATH"
        );

        Ok(Self {
            args: build_args(config, nixos_config, home_config, out_link)?,
        })
    }
}

impl Runner for Nom {
    fn command(&self) -> Command {
        let mut command = Command::new("nom");
        command
            .arg("build")
            .args(&self.args.flags)
            .args(&self.args.targets);
        command
    }
}
