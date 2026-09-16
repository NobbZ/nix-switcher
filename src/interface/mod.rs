use clap::{crate_authors, Args, Parser, Subcommand};
use clap_complete::Shell;

#[derive(Debug, Parser)]
#[command(version, author = crate_authors!())]
pub struct SwParser {
    #[command(subcommand)]
    pub command: Option<SubCommand>,
}

#[derive(Debug, Subcommand)]
#[command()]
pub enum SubCommand {
    /// Generate shell completions
    Completions(Completions),
}

#[derive(Debug, Args)]
#[command()]
pub struct Completions {
    /// Shell to generate completions for
    #[clap()]
    pub shell: Shell,

    /// filename to write the completions to (- for stdout)
    #[clap(short, long, default_value = "-")]
    pub file: String,
}

#[cfg(test)]
mod tests {
    use clap_complete::Shell;

    use super::*;

    #[test]
    fn no_subcommand_is_valid() {
        let parser = SwParser::try_parse_from(["switcher"]).expect("parsing without args");

        assert!(parser.command.is_none());
    }

    #[test]
    fn completions_defaults_to_stdout() {
        let parser =
            SwParser::try_parse_from(["switcher", "completions", "bash"]).expect("parsing");

        let SubCommand::Completions(completions) = parser.command.expect("subcommand");
        assert_eq!(Shell::Bash, completions.shell);
        assert_eq!("-", completions.file);
    }

    #[test]
    fn completions_accepts_a_custom_file() {
        let parser = SwParser::try_parse_from(["switcher", "completions", "zsh", "-f", "/tmp/out"])
            .expect("parsing");

        let SubCommand::Completions(completions) = parser.command.expect("subcommand");
        assert_eq!(Shell::Zsh, completions.shell);
        assert_eq!("/tmp/out", completions.file);
    }

    #[test]
    fn invalid_shell_is_rejected() {
        let err = SwParser::try_parse_from(["switcher", "completions", "nonsense"]).unwrap_err();

        assert_eq!(clap::error::ErrorKind::InvalidValue, err.kind());
    }
}
