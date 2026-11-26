use std::path::Path;

use eyre::Result;
use tokio::process::Command;

use crate::{
    config::Config, runner::{build_args, BuildArgs, Runner}
};

pub struct Nix {
    args: BuildArgs,
}

impl Nix {
    pub(crate) fn from_config(
        config: &Config,
        nixos_config: Option<&str>,
        home_config: &str,
        out_link: &Path,
    ) -> Result<Self> {
        Ok(Self {
            args: build_args(config, nixos_config, home_config, out_link)?,
        })
    }
}

impl Runner for Nix {
    fn command(&self) -> Command {
        let mut command = Command::new("nix");
        command
            .arg("build")
            .args(&self.args.flags)
            .args(&self.args.targets);
        command
    }
}
