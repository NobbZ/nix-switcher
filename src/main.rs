#![warn(clippy::unwrap_used)]
use clap::Parser;
use eyre::{Result, WrapErr};
use switcher::{
    interface::{execute, SwParser}, provider::github::Github, system::System
};
use tracing::Level;
use tracing_subscriber::FmtSubscriber;
#[tokio::main]
async fn main() -> Result<()> {
    let args = <SwParser as Parser>::parse();
    color_eyre::install().wrap_err("installing 'color-eyre'")?;
    FmtSubscriber::builder().with_max_level(Level::DEBUG).init();
    let system = System::default();
    let github = Github::new(&system);
    execute(args, &github).await
}
