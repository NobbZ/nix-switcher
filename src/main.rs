#![warn(clippy::unwrap_used)]

use core::panic;
use std::{io, path::Path};

use clap::{CommandFactory, Parser};
use clap_complete::generate;
use eyre::{ensure, Result, WrapErr};
use futures::future;
use microxdg::XdgApp;
use switcher::{
    config::Config, interface::{Completions, SubCommand, SwParser}, runner, system::System
};
use tokio::{self, process::Command};
use tracing::{Instrument, Level};
use tracing_subscriber::FmtSubscriber;

#[tokio::main]
async fn main() -> Result<()> {
    let args = <SwParser as Parser>::parse();

    color_eyre::install().wrap_err("installing 'color-eyre'")?;
    FmtSubscriber::builder().with_max_level(Level::DEBUG).init();

    if let Some(SubCommand::Completions(Completions { shell, file })) = args.command {
        ensure!(
            file == "-",
            "Writing completions elsewhere than stdout is currently not supported"
        );
        let mut app = <SwParser as CommandFactory>::command();
        generate(shell, &mut app, "switcher", &mut io::stdout());
        return Ok(());
    }

    tracing::info!("Gathering info");

    let system = System::default();
    let xdg_app = XdgApp::new("switcher")?;

    let conf: Config = Config::figment(&xdg_app)?.extract()?;
    let rc = &conf.repo;

    let sha1_promise =
        switcher::provider::github::get_latest_commit(&rc.owner, &rc.repo, rc.branch.as_deref());
    let host_promise = system.get_hostname();
    let user_promise = system.get_username();
    let temp_promise = system.get_tempfldr();
    let gh_promise = system.find_gh();

    let info_promise = future::join4(sha1_promise, host_promise, user_promise, temp_promise)
        .instrument(tracing::trace_span!("gathering info"));

    let (gh_res, (sha1_res, host_res, user_res, temp_res)) = future::join(gh_promise, info_promise)
        .instrument(tracing::trace_span!("awaiting data collection"))
        .await;

    let (sha1, host, user, temp, gh) = (sha1_res?, host_res?, user_res?, temp_res?, gh_res?);

    tracing::info!(%sha1, %host, %user, %temp, ?gh, "Gathered info");

    if gh.is_none() {
        panic!("GH-CLI not found");
    }

    tracing::info!("Building strings");

    let flake_url = format!("github:{}/{}?ref={}", rc.owner, rc.repo, sha1);
    let nixos_config = switcher::format_nixos_config(&system, &flake_url, &host).await;
    let nixos_rebuild = format!("{flake_url}#{host}");
    let home_config = format!("{flake_url}#homeConfigurations.\"{user}@{host}\".activationPackage");
    let home_manager = format!("{flake_url}#{user}@{host}");
    let out_link = Path::new(&temp).join("result");

    let mut build_command = runner::from_config(
        &system,
        &conf,
        nixos_config.as_deref(),
        &home_config,
        &out_link,
    )
    .await?
    .command();

    tracing::info!(%flake_url, ?nixos_config, %nixos_rebuild, %home_config, %home_manager, ?out_link, "Built strings");
    tracing::info!("Starting to build");

    system
        .spawn_command(&mut build_command)
        .instrument(tracing::debug_span!("build"))
        .await?;

    tracing::info!("Finished building");
    if let (Some(true) | None, Some(_)) = (conf.activators.nixos, nixos_config) {
        tracing::info!(%host, "Switching system configuration");

        system
            .spawn_command(Command::new("nixos-rebuild").args([
                "switch",
                "--elevate=sudo",
                "--flake",
                &nixos_rebuild,
            ]))
            .instrument(tracing::debug_span!("nixos_switch"))
            .await?;

        tracing::info!(%host, "Switched system configuration");
    } else {
        tracing::info!(%host, "Not a NixOS, skipping activation");
    }
    tracing::info!(%user, %host, "Switching user configuration");

    if conf.activators.home_manager {
        system
            .spawn_command(Command::new("home-manager").args(["switch", "--flake", &home_manager]))
            .instrument(tracing::debug_span!("home_switch"))
            .await?;
    }

    tracing::info!(%user, %host, "Switched user configuration");
    tracing::info!(%temp, "Cleaning up");

    system
        .spawn_command(Command::new("rm").args(["-rfv", &temp]))
        .await?;

    Ok(())
}
