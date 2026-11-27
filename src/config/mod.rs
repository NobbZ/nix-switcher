use std::path::PathBuf;

use eyre::Result;
use figment::{
    providers::{Env, Format, Json, Serialized, Toml, Yaml}, Figment
};
use microxdg::XdgApp;
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Deserialize, Serialize, Default)]
pub struct Config {
    pub repo: RepoConfig,
    pub activators: ActivatorConfig,
    pub runner: RunnerConfig,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct RepoConfig {
    pub owner: String,
    pub repo: String,
    pub branch: Option<String>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct ActivatorConfig {
    pub nixos: Option<bool>,
    pub home_manager: bool,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Default, Deserialize, Serialize)]
pub enum RunnerConfig {
    #[serde(alias = "nix")]
    Nix,
    #[default]
    #[serde(alias = "nom")]
    Nom,
    #[serde(alias = "rom")]
    Rom,
}

impl Config {
    #[allow(deprecated)]
    pub fn figment(xdg: &XdgApp) -> Result<Figment> {
        let mut folders = vec![xdg.app_config()?];
        folders.append(xdg.app_sys_config()?.as_mut());

        Ok(Config::figment_with_folders(folders))
    }

    fn figment_with_folders(folders: Vec<PathBuf>) -> Figment {
        let mut figment = Figment::from(Serialized::defaults(Config::default()));

        for folder in folders {
            tracing::info!("Considering {:?} for configuration", &folder);
            figment = figment
                .merge(Toml::file(folder.join("config.toml")))
                .merge(Yaml::file(folder.join("config.yaml")))
                .merge(Yaml::file(folder.join("config.yml")))
                .merge(Json::file(folder.join("config.json")));
        }

        figment.merge(Env::prefixed("SWITCHER_"))
    }
}

impl Default for RepoConfig {
    fn default() -> Self {
        RepoConfig {
            // TODO: find a sensible default, maybe username? Or read from `gh`-CLI?
            owner: "".to_string(),
            repo: "nixos-config".to_string(),
            branch: None,
        }
    }
}

impl Default for ActivatorConfig {
    fn default() -> Self {
        ActivatorConfig {
            nixos: None,
            home_manager: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use microxdg::XdgApp;

    use super::*;

    type TempDir = tempfile::TempDir;

    fn tempdir_with_config(files: &[(&str, &str)]) -> TempDir {
        let dir = tempfile::Builder::new()
            .prefix("switcher-config-test-")
            .tempdir()
            .expect("creating tempdir");
        for (filename, content) in files {
            fs::write(dir.path().join(filename), content).expect("writing config file");
        }
        dir
    }

    #[test]
    fn defaults_apply_without_any_config() {
        let config: Config = Config::figment_with_folders(vec![])
            .extract()
            .expect("extracting config");

        assert_eq!(Config::default(), config);
        assert_eq!("", config.repo.owner);
        assert_eq!("nixos-config", config.repo.repo);
        assert_eq!(None, config.repo.branch);
        assert_eq!(None, config.activators.nixos);
        assert!(config.activators.home_manager);
        assert_eq!(RunnerConfig::Nom, config.runner);
    }

    #[test]
    fn toml_config_is_loaded_and_merged_with_defaults() {
        let dir = tempdir_with_config(&[(
            "config.toml",
            "repo.owner = \"example\"\nrepo.repo = \"dotfiles\"\nactivators.nixos = true\n",
        )]);
        let config: Config = Config::figment_with_folders(vec![dir.path().to_path_buf()])
            .extract()
            .expect("extracting config");

        assert_eq!("example", config.repo.owner);
        assert_eq!("dotfiles", config.repo.repo);
        assert_eq!(Some(true), config.activators.nixos);
        assert!(config.activators.home_manager);
    }

    #[test]
    fn yaml_config_is_loaded() {
        let dir = tempdir_with_config(&[(
            "config.yaml",
            "repo:\n  owner: example\n  repo: dotfiles\nactivators:\n  nixos: false\n",
        )]);
        let config: Config = Config::figment_with_folders(vec![dir.path().to_path_buf()])
            .extract()
            .expect("extracting config");

        assert_eq!("example", config.repo.owner);
        assert_eq!("dotfiles", config.repo.repo);
        assert_eq!(Some(false), config.activators.nixos);
    }

    #[test]
    fn yml_config_is_loaded() {
        let dir = tempdir_with_config(&[("config.yml", "repo:\n  owner: example\n")]);
        let config: Config = Config::figment_with_folders(vec![dir.path().to_path_buf()])
            .extract()
            .expect("extracting config");

        assert_eq!("example", config.repo.owner);
        assert_eq!("nixos-config", config.repo.repo);
    }

    #[test]
    fn runner_config_is_loaded() {
        let dir = tempdir_with_config(&[("config.toml", "runner = \"rom\"\n")]);
        let config: Config = Config::figment_with_folders(vec![dir.path().to_path_buf()])
            .extract()
            .expect("extracting config");

        assert_eq!(RunnerConfig::Rom, config.runner);
    }

    #[test]
    fn json_config_is_loaded() {
        let dir = tempdir_with_config(&[(
            "config.json",
            "{\"repo\": {\"owner\": \"example\", \"repo\": \"dotfiles\"}}\n",
        )]);
        let config: Config = Config::figment_with_folders(vec![dir.path().to_path_buf()])
            .extract()
            .expect("extracting config");

        assert_eq!("example", config.repo.owner);
        assert_eq!("dotfiles", config.repo.repo);
    }

    #[test]
    fn figment_reads_config_from_xdg_folders() {
        let _lock = crate::test_support::EnvLock::acquire();

        let config_dir = tempdir_with_config(&[]);
        let app_dir = config_dir.path().join("switcher");
        fs::create_dir(&app_dir).expect("creating app config dir");
        fs::write(app_dir.join("config.toml"), "repo.owner = \"xdg-owner\"\n")
            .expect("writing config file");
        let sys_config_dir = tempdir_with_config(&[]);

        let _config_home = crate::test_support::EnvGuard::set("XDG_CONFIG_HOME", config_dir.path());
        let _config_dirs =
            crate::test_support::EnvGuard::set("XDG_CONFIG_DIRS", sys_config_dir.path());

        let xdg = XdgApp::new("switcher").expect("creating xdg app");
        let config: Config = Config::figment(&xdg)
            .expect("building figment")
            .extract()
            .expect("extracting config");

        assert_eq!("xdg-owner", config.repo.owner);
        assert_eq!("nixos-config", config.repo.repo);
    }
}
