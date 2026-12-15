// Copyright 2026 Renato Cavalcanti
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Finds the factory root, the server port, the MCP port, the repos, the GitHub user, the GitHub sign-in hosts, the allowed hosts and the terminal wrapper from `~/.jam-factory/config.json`.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use thiserror::Error;

pub const CONFIG_DIR: &str = ".jam-factory";
pub const CONFIG_FILE: &str = "config.json";
pub const DEFAULT_ROOT: &str = "factory";
pub const DEFAULT_PORT: u16 = 8731;
pub const PORT_VAR: &str = "JAM_FACTORY_PORT";
pub const DEFAULT_MCP_PORT: u16 = 8732;
pub const MCP_PORT_VAR: &str = "JAM_FACTORY_MCP_PORT";

/// A config file that cannot be read, with its path and the reason.
#[derive(Debug, Error)]
#[error("Cannot read the factory root from {}: {reason}", path.display())]
pub struct RootError {
    pub path: PathBuf,
    pub reason: String,
}

/// A server port that cannot be read from the config file or from the variable `name`.
#[derive(Debug, Error)]
pub enum PortError {
    #[error("Cannot read the server port from {}: {reason}", path.display())]
    Config { path: PathBuf, reason: String },

    #[error("Cannot read the server port from {name}: {value:?} is not between 1 and 65535")]
    Var { name: &'static str, value: OsString },
}

/// A config file whose repos cannot be read, with its path and the reason.
#[derive(Debug, Error)]
#[error("Cannot read the repos from {}: {reason}", path.display())]
pub struct ReposError {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Default, Deserialize)]
struct RootConfig {
    root: Option<String>,
}

/// A config file whose allowed hosts cannot be read, with its path and the reason.
#[derive(Debug, Error)]
#[error("Cannot read allowedHosts from {}: {reason}", path.display())]
pub struct AllowedHostsError {
    pub path: PathBuf,
    pub reason: String,
}

/// A port setting: its variable, its config field and its default.
struct PortSetting {
    var: &'static str,
    field: &'static str,
    default: u16,
}

const SERVER_PORT: PortSetting = PortSetting {
    var: PORT_VAR,
    field: "port",
    default: DEFAULT_PORT,
};

const MCP_PORT: PortSetting = PortSetting {
    var: MCP_PORT_VAR,
    field: "mcpPort",
    default: DEFAULT_MCP_PORT,
};

#[derive(Default, Deserialize)]
struct PortConfig {
    port: Option<u16>,
}

#[derive(Default, Deserialize)]
struct McpPortConfig {
    #[serde(rename = "mcpPort")]
    port: Option<u16>,
}

#[derive(Default, Deserialize)]
struct AllowedHostsConfig {
    #[serde(rename = "allowedHosts")]
    hosts: Option<Vec<String>>,
}

/// A config file whose terminal wrapper cannot be read, with its path and the reason.
#[derive(Debug, Error)]
#[error("Cannot read terminalWrapper from {}: {reason}", path.display())]
pub struct TerminalWrapperError {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Default, Deserialize)]
struct TerminalWrapperConfig {
    #[serde(rename = "terminalWrapper")]
    wrapper: Option<Vec<String>>,
}

/// A config file whose GitHub user cannot be read, with its path and the reason.
#[derive(Debug, Error)]
#[error("Cannot read the GitHub user from {}: {reason}", path.display())]
pub struct GithubUserError {
    pub path: PathBuf,
    pub reason: String,
}

/// A config file whose GitHub sign-in hosts cannot be read, with its path and the reason.
#[derive(Debug, Error)]
#[error("Cannot read githubSignInHosts from {}: {reason}", path.display())]
pub struct SignInHostsError {
    pub path: PathBuf,
    pub reason: String,
}

/// One entry of `repos`: a local `org/repo` with its checkout, GitHub name, spec folder, PR setting, display name, optional Rex template and optional PR poll minutes.
#[derive(Debug, Clone, PartialEq)]
pub struct RepoEntry {
    pub key: String,
    pub location: PathBuf,
    pub github: String,
    pub spec_dir: Option<String>,
    pub pr_enabled: bool,
    pub name: Option<String>,
    pub rex_template: Option<PathBuf>,
    pub pr_poll_minutes: Option<i64>,
}

#[derive(Default, Deserialize)]
struct ReposConfig {
    repos: Option<Value>,
    github: Option<Value>,
}

#[derive(Deserialize)]
struct RepoConfig {
    location: Option<String>,
    github: Option<String>,
    #[serde(rename = "specDir")]
    spec_dir: Option<String>,
    #[serde(rename = "prEnabled")]
    pr_enabled: Option<bool>,
    name: Option<String>,
    #[serde(
        rename = "rexTemplate",
        default,
        deserialize_with = "template_reference"
    )]
    rex_template: Option<String>,
    #[serde(rename = "prPollMinutes", default, deserialize_with = "poll_minutes")]
    pr_poll_minutes: Option<i64>,
}

/// Reads a configured template path, rejecting explicit null and other non-string values.
fn template_reference<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    String::deserialize(deserializer)
        .map(Some)
        .map_err(|error| serde::de::Error::custom(format!("rexTemplate: {error}")))
}

/// Reads the minutes between two PR polls, rejecting explicit null and other non-integer values.
fn poll_minutes<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<i64>, D::Error> {
    i64::deserialize(deserializer)
        .map(Some)
        .map_err(|error| serde::de::Error::custom(format!("prPollMinutes: {error}")))
}

#[derive(Default, Deserialize)]
struct GithubUserConfig {
    #[serde(rename = "githubUser")]
    github_user: Option<String>,
}

#[derive(Default, Deserialize)]
struct SignInHostsConfig {
    #[serde(rename = "githubSignInHosts")]
    hosts: Option<Vec<String>>,
}

/// Returns the factory root for the home folder `home`.
pub fn resolve(home: &Path) -> Result<PathBuf, RootError> {
    let dir = home.join(CONFIG_DIR);
    let path = dir.join(CONFIG_FILE);
    let default = dir.join(DEFAULT_ROOT);

    let error = |reason: String| RootError {
        path: path.clone(),
        reason,
    };

    let config: RootConfig = read_config(&path).map_err(error)?;

    let Some(root) = config.root else {
        return Ok(default);
    };

    let expanded = expand(home, &root);
    if !expanded.is_absolute() {
        return Err(error(format!("root {root:?} is not an absolute path")));
    }

    Ok(expanded)
}

/// Returns the server port from `JAM_FACTORY_PORT`, else from the config for the home folder `home`.
pub fn resolve_port(home: &Path) -> Result<u16, PortError> {
    resolve_port_with(home, env::var_os(PORT_VAR))
}

/// Returns the server port from `var`, else from the config for the home folder `home`.
fn resolve_port_with(home: &Path, var: Option<OsString>) -> Result<u16, PortError> {
    port_with(home, &SERVER_PORT, var, |config: PortConfig| config.port)
}

/// Returns the MCP port from `JAM_FACTORY_MCP_PORT`, else from the config for the home folder `home`.
pub fn resolve_mcp_port(home: &Path) -> Result<u16, PortError> {
    resolve_mcp_port_with(home, env::var_os(MCP_PORT_VAR))
}

/// Returns the MCP port from `var`, else from the config for the home folder `home`.
fn resolve_mcp_port_with(home: &Path, var: Option<OsString>) -> Result<u16, PortError> {
    port_with(home, &MCP_PORT, var, |config: McpPortConfig| config.port)
}

/// Returns the port of `setting` from `var`, else the one that `field` takes from the config for the home folder `home`.
fn port_with<T: Default + DeserializeOwned>(
    home: &Path,
    setting: &PortSetting,
    var: Option<OsString>,
    field: impl FnOnce(T) -> Option<u16>,
) -> Result<u16, PortError> {
    if let Some(value) = var {
        return parse_port_var(setting.var, value);
    }

    let path = home.join(CONFIG_DIR).join(CONFIG_FILE);

    let error = |reason: String| PortError::Config {
        path: path.clone(),
        reason,
    };

    let config: T = read_config(&path).map_err(error)?;

    match field(config) {
        None => Ok(setting.default),
        Some(0) => Err(error(format!(
            "{} 0 is not between 1 and 65535",
            setting.field
        ))),
        Some(port) => Ok(port),
    }
}

/// Parses the value of the variable `name` as a port from 1 to 65535.
fn parse_port_var(name: &'static str, value: OsString) -> Result<u16, PortError> {
    let port = value.to_str().and_then(|text| text.parse::<u16>().ok());

    match port {
        Some(port) if port != 0 => Ok(port),
        _ => Err(PortError::Var { name, value }),
    }
}

/// Returns the main checkouts listed in the config for the home folder `home`.
pub fn resolve_repos(home: &Path) -> Result<Vec<PathBuf>, ReposError> {
    let entries = resolve_repo_entries(home)?;

    Ok(entries.into_iter().map(|entry| entry.location).collect())
}

/// Returns the entries of `repos` in the config for the home folder `home`, in file order.
pub fn resolve_repo_entries(home: &Path) -> Result<Vec<RepoEntry>, ReposError> {
    let path = home.join(CONFIG_DIR).join(CONFIG_FILE);

    let error = |reason: String| ReposError {
        path: path.clone(),
        reason,
    };

    let config: ReposConfig = read_config(&path).map_err(error)?;

    let repos = match config.repos {
        None => serde_json::Map::new(),
        Some(Value::Object(repos)) => repos,
        Some(Value::Array(_)) => {
            return Err(error(
                "repos is a list; use an object keyed by org/repo, see the README".to_string(),
            ));
        }
        Some(other) => return Err(error(format!("repos {other} is not an object"))),
    };

    if config.github.is_some() {
        return Err(error(
            "github moved into each repos entry, see the README".to_string(),
        ));
    }

    repos
        .into_iter()
        .map(|(key, value)| repo_entry(home, key, value).map_err(error))
        .collect()
}

/// Returns the entry of `repos` at `key`, with the defaults of its missing fields.
fn repo_entry(home: &Path, key: String, value: Value) -> Result<RepoEntry, String> {
    if !is_repo_name(&key) {
        return Err(format!("repo {key:?} is not org/repo"));
    }

    let config: RepoConfig =
        serde_json::from_value(value).map_err(|e| format!("repo {key:?}: {e}"))?;

    let location = match &config.location {
        Some(location) => expand(home, location),
        None => home.join("Sources").join(&key).join("main"),
    };

    if !location.is_absolute() {
        return Err(format!(
            "location {location:?} of {key:?} is not an absolute path"
        ));
    }

    match location_names(&location) {
        Some(names) if names == key => {}
        Some(names) => {
            return Err(format!(
                "repo {key:?} does not match {names:?}, the folders of its location {location:?}"
            ));
        }
        None => {
            return Err(format!(
                "location {location:?} of {key:?} has no org and repo folders"
            ));
        }
    }

    let github = config.github.unwrap_or_else(|| key.clone());
    if !is_repo_name(&github) {
        return Err(format!(
            "GitHub name {github:?} of {key:?} is not owner/name"
        ));
    }

    if let Some(spec_dir) = &config.spec_dir
        && !is_spec_dir(spec_dir)
    {
        return Err(format!(
            "specDir {spec_dir:?} of {key:?} is not a relative path of folder names"
        ));
    }

    if let Some(name) = &config.name
        && name.trim().is_empty()
    {
        return Err(format!("name of {key:?} is blank"));
    }

    let rex_template = config
        .rex_template
        .map(|reference| {
            if reference.trim().is_empty() {
                return Err(format!("rexTemplate of {key:?} is blank"));
            }
            let path = expand(home, &reference);
            Ok(if path.is_absolute() {
                path
            } else {
                home.join("Sources").join(path)
            })
        })
        .transpose()?;

    Ok(RepoEntry {
        key,
        location,
        github,
        spec_dir: config.spec_dir,
        pr_enabled: config.pr_enabled.unwrap_or(true),
        name: config.name,
        rex_template,
        pr_poll_minutes: config.pr_poll_minutes,
    })
}

/// Returns `org/repo` from the names of the folder above the parent of `location` and of the parent.
fn location_names(location: &Path) -> Option<String> {
    let parent = location.parent()?;
    let repo = parent.file_name()?.to_str()?;
    let org = parent.parent()?.file_name()?.to_str()?;

    Some(format!("{org}/{repo}"))
}

/// Tells whether `spec_dir` is a non-empty relative path made only of folder names.
fn is_spec_dir(spec_dir: &str) -> bool {
    !spec_dir.is_empty()
        && Path::new(spec_dir)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

/// Returns the `githubUser` of the config for the home folder `home`, or `None` when it is missing or blank.
pub fn resolve_github_user(home: &Path) -> Result<Option<String>, GithubUserError> {
    let path = home.join(CONFIG_DIR).join(CONFIG_FILE);

    let config: GithubUserConfig = read_config(&path).map_err(|reason| GithubUserError {
        path: path.clone(),
        reason,
    })?;

    let user = config.github_user.map(|user| user.trim().to_string());

    Ok(user.filter(|user| !user.is_empty()))
}

/// Returns the `githubSignInHosts` patterns of the config for the home folder `home`, lowercased and trimmed.
pub fn resolve_sign_in_hosts(home: &Path) -> Result<Vec<String>, SignInHostsError> {
    let path = home.join(CONFIG_DIR).join(CONFIG_FILE);

    let error = |reason: String| SignInHostsError {
        path: path.clone(),
        reason,
    };

    let config: SignInHostsConfig = read_config(&path).map_err(error)?;

    let mut hosts = Vec::new();
    for host in config.hosts.unwrap_or_default() {
        let pattern = host.trim().to_lowercase();
        if !is_host_pattern(&pattern) {
            return Err(error(format!(
                "host {host:?} is not a host or *. plus a domain"
            )));
        }

        hosts.push(pattern);
    }

    Ok(hosts)
}

/// Returns the `allowedHosts` of the config for the home folder `home`.
pub fn resolve_allowed_hosts(home: &Path) -> Result<Vec<String>, AllowedHostsError> {
    let path = home.join(CONFIG_DIR).join(CONFIG_FILE);

    let error = |reason: String| AllowedHostsError {
        path: path.clone(),
        reason,
    };

    let config: AllowedHostsConfig = read_config(&path).map_err(error)?;
    let hosts = config.hosts.unwrap_or_default();

    if let Some(host) = hosts.iter().find(|host| !is_allowed_host(host)) {
        return Err(error(format!("host {host:?} is empty or holds a : or a /")));
    }

    Ok(hosts)
}

/// Tells whether `host` is a non-empty string without `:` or `/`.
fn is_allowed_host(host: &str) -> bool {
    !host.is_empty() && !host.contains([':', '/'])
}

/// Returns the `terminalWrapper` command of the config for the home folder `home`, or `None` when it is missing.
pub fn resolve_terminal_wrapper(home: &Path) -> Result<Option<Vec<String>>, TerminalWrapperError> {
    let path = home.join(CONFIG_DIR).join(CONFIG_FILE);

    let error = |reason: String| TerminalWrapperError {
        path: path.clone(),
        reason,
    };

    let config: TerminalWrapperConfig = read_config(&path).map_err(error)?;

    let Some(wrapper) = config.wrapper else {
        return Ok(None);
    };

    if wrapper.is_empty() {
        return Err(error("the list is empty".to_string()));
    }

    if wrapper.iter().any(String::is_empty) {
        return Err(error("the list holds an empty string".to_string()));
    }

    Ok(Some(wrapper))
}

/// Tells whether `pattern` is a host, or `*.` plus a domain, made of letters, digits, `-` and dots.
fn is_host_pattern(pattern: &str) -> bool {
    let domain = pattern.strip_prefix("*.").unwrap_or(pattern);

    domain.split('.').all(|label| {
        !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

/// Tells whether `text` is two non-empty parts split by one `/`.
fn is_repo_name(text: &str) -> bool {
    match text.split_once('/') {
        Some((owner, name)) => !owner.is_empty() && !name.is_empty() && !name.contains('/'),
        None => false,
    }
}

/// Reads and parses the config file at `path`, or returns an empty config when it is missing.
fn read_config<T: Default + DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e.to_string()),
    };

    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Replaces a leading `~` in `root` with `home`.
fn expand(home: &Path, root: &str) -> PathBuf {
    if root == "~" {
        return home.to_path_buf();
    }

    match root.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(root),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_config(home: &Path, text: &str) -> PathBuf {
        let dir = home.join(".jam-factory");
        fs::create_dir_all(&dir).unwrap();

        let config = dir.join("config.json");
        fs::write(&config, text).unwrap();
        config
    }

    #[test]
    fn default_root_without_config() {
        let home = tempfile::tempdir().unwrap();

        let root = resolve(home.path()).unwrap();

        assert_eq!(root, home.path().join(".jam-factory").join("factory"));
    }

    #[test]
    fn config_root_wins() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "root": "/x/y" }"#);

        let root = resolve(home.path()).unwrap();

        assert_eq!(root, PathBuf::from("/x/y"));
    }

    #[test]
    fn tilde_expands() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "root": "~/f" }"#);

        let root = resolve(home.path()).unwrap();

        assert_eq!(root, home.path().join("f"));
    }

    #[test]
    fn config_without_root_uses_default() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), "{}");

        let root = resolve(home.path()).unwrap();

        assert_eq!(root, home.path().join(".jam-factory").join("factory"));
    }

    #[test]
    fn bad_config_is_an_error() {
        let home = tempfile::tempdir().unwrap();

        for text in [
            "not json",
            r#"{ "root": 3 }"#,
            r#"{ "root": "factory" }"#,
            r#"{ "root": "" }"#,
            r#"{ "root": "~user/x" }"#,
            r#"{ "root": "$HOME/f" }"#,
        ] {
            let config = write_config(home.path(), text);

            let err = resolve(home.path()).unwrap_err();

            assert!(
                err.to_string().contains(&config.display().to_string()),
                "{text}: {err}"
            );
        }
    }

    #[test]
    fn default_port_without_config() {
        let home = tempfile::tempdir().unwrap();

        let port = resolve_port_with(home.path(), None).unwrap();

        assert_eq!(port, 8731);
    }

    #[test]
    fn config_without_port_uses_default() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "root": "/x/y" }"#);

        let port = resolve_port_with(home.path(), None).unwrap();

        assert_eq!(port, 8731);
    }

    #[test]
    fn config_port_wins() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "port": 9000 }"#);

        let port = resolve_port_with(home.path(), None).unwrap();

        assert_eq!(port, 9000);
    }

    #[test]
    fn bad_port_is_an_error() {
        let home = tempfile::tempdir().unwrap();

        for text in [
            r#"{ "port": 0 }"#,
            r#"{ "port": 65536 }"#,
            r#"{ "port": "8731" }"#,
            r#"{ "port": -1 }"#,
            "not json",
        ] {
            let config = write_config(home.path(), text);

            let err = resolve_port_with(home.path(), None).unwrap_err();

            assert!(
                err.to_string().contains(&config.display().to_string()),
                "{text}: {err}"
            );
        }
    }

    #[test]
    fn port_var_wins_over_config() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "port": 9000 }"#);

        let port = resolve_port_with(home.path(), Some("8732".into())).unwrap();

        assert_eq!(port, 8732);
    }

    #[test]
    fn port_var_ignores_a_bad_config() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), "not json");

        let port = resolve_port_with(home.path(), Some("8732".into())).unwrap();

        assert_eq!(port, 8732);
    }

    #[test]
    fn unset_port_var_uses_config() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "port": 9000 }"#);

        let port = resolve_port_with(home.path(), None).unwrap();

        assert_eq!(port, 9000);
    }

    #[test]
    fn bad_port_var_is_an_error() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "port": 9000 }"#);

        for value in ["", "0", "65536", "-1", "abc", " 8732", "8732.0"] {
            let err = resolve_port_with(home.path(), Some(value.into())).unwrap_err();

            assert!(
                err.to_string().contains("JAM_FACTORY_PORT"),
                "{value}: {err}"
            );
            assert!(
                err.to_string().contains(&format!("{value:?}")),
                "{value}: {err}"
            );
        }
    }

    #[test]
    fn mcp_port_defaults_to_8732() {
        let home = tempfile::tempdir().unwrap();

        let port = resolve_mcp_port_with(home.path(), None).unwrap();
        assert_eq!(port, 8732);

        write_config(home.path(), r#"{ "port": 9000 }"#);
        let port = resolve_mcp_port_with(home.path(), None).unwrap();
        assert_eq!(port, 8732);
    }

    #[test]
    fn mcp_port_reads_the_var_then_the_config() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "mcpPort": 9001 }"#);

        let port = resolve_mcp_port_with(home.path(), None).unwrap();
        assert_eq!(port, 9001);

        let port = resolve_mcp_port_with(home.path(), Some("9002".into())).unwrap();
        assert_eq!(port, 9002);
    }

    #[test]
    fn bad_mcp_port_names_its_variable() {
        let home = tempfile::tempdir().unwrap();

        let err = resolve_mcp_port_with(home.path(), Some("x".into())).unwrap_err();
        assert!(err.to_string().contains("JAM_FACTORY_MCP_PORT"), "{err}");
        assert!(err.to_string().contains(r#""x""#), "{err}");

        let config = write_config(home.path(), r#"{ "mcpPort": 0 }"#);
        let err = resolve_mcp_port_with(home.path(), None).unwrap_err();
        assert!(
            err.to_string().contains(&config.display().to_string()),
            "{err}"
        );
        assert!(err.to_string().contains("mcpPort"), "{err}");
    }

    #[test]
    fn bad_port_does_not_break_root() {
        let home = tempfile::tempdir().unwrap();

        write_config(home.path(), r#"{ "root": "/x/y", "port": 70000 }"#);
        let root = resolve(home.path()).unwrap();
        assert_eq!(root, PathBuf::from("/x/y"));

        write_config(home.path(), r#"{ "port": "9000" }"#);
        let root = resolve(home.path()).unwrap();
        assert_eq!(root, home.path().join(".jam-factory").join("factory"));
    }

    #[test]
    fn bad_root_does_not_break_port() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "root": 3, "port": 9000 }"#);

        let port = resolve_port_with(home.path(), None).unwrap();

        assert_eq!(port, 9000);
    }

    #[test]
    fn repo_entries_default_location_and_github() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "repos": { "a/b": {} } }"#);

        let entries = resolve_repo_entries(home.path()).unwrap();

        assert_eq!(
            entries,
            vec![RepoEntry {
                key: "a/b".to_string(),
                location: home.path().join("Sources/a/b/main"),
                github: "a/b".to_string(),
                spec_dir: None,
                pr_enabled: true,
                name: None,
                rex_template: None,
                pr_poll_minutes: None,
            }]
        );
    }

    #[test]
    fn repo_entries_take_explicit_fields() {
        let home = tempfile::tempdir().unwrap();
        write_config(
            home.path(),
            r#"{ "repos": { "x/r": { "location": "~/c/x/r/main", "github": "o/n", "specDir": "specs", "prEnabled": false, "name": "Bar" } } }"#,
        );

        let entries = resolve_repo_entries(home.path()).unwrap();

        assert_eq!(
            entries,
            vec![RepoEntry {
                key: "x/r".to_string(),
                location: home.path().join("c/x/r/main"),
                github: "o/n".to_string(),
                spec_dir: Some("specs".to_string()),
                pr_enabled: false,
                name: Some("Bar".to_string()),
                rex_template: None,
                pr_poll_minutes: None,
            }]
        );
    }

    #[test]
    fn rex_template_defaults_to_none() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "repos": { "a/b": {} } }"#);

        let entries = resolve_repo_entries(home.path()).unwrap();

        assert_eq!(entries[0].rex_template, None);
    }

    #[test]
    fn repo_entries_share_resolved_rex_templates_without_reading_them() {
        let home = tempfile::tempdir().unwrap();

        for (reference, expected) in [
            (
                "/shared templates/dev.json",
                PathBuf::from("/shared templates/dev.json"),
            ),
            (
                "dotfiles/rex/shared dev.json",
                home.path().join("Sources/dotfiles/rex/shared dev.json"),
            ),
            (
                "~/templates/shared dev.json",
                home.path().join("templates/shared dev.json"),
            ),
        ] {
            let config = serde_json::json!({"repos": {
                "a/b": {"location": "/checkouts/a/b/main", "rexTemplate": reference},
                "x/y": {"location": "/elsewhere/x/y/main", "rexTemplate": reference}
            }});
            write_config(home.path(), &config.to_string());

            let entries = resolve_repo_entries(home.path()).unwrap();

            assert_eq!(entries.len(), 2);
            assert_eq!(entries[0].rex_template.as_ref(), Some(&expected));
            assert_eq!(entries[1].rex_template.as_ref(), Some(&expected));
            assert_eq!(entries[0].location, PathBuf::from("/checkouts/a/b/main"));
            assert_eq!(entries[1].location, PathBuf::from("/elsewhere/x/y/main"));
        }
    }

    #[test]
    fn blank_or_non_string_rex_template_is_an_error() {
        let home = tempfile::tempdir().unwrap();

        for reference in ["\"\"", "\"  \\t\"", "null", "3", "true", "[]", "{}"] {
            let text = format!(r#"{{"repos": {{"a/b": {{"rexTemplate": {reference}}}}}}}"#);
            let config = write_config(home.path(), &text);

            let err = resolve_repo_entries(home.path()).unwrap_err();

            assert!(
                err.to_string().contains(&config.display().to_string()),
                "{reference}: {err}"
            );
            assert!(err.reason.contains("rexTemplate"), "{reference}: {err}");
            assert!(err.reason.contains("a/b"), "{reference}: {err}");
        }
    }

    #[test]
    fn pr_enabled_defaults_to_true() {
        let home = tempfile::tempdir().unwrap();
        write_config(
            home.path(),
            r#"{ "repos": { "x/r": { "location": "~/c/x/r/main" } } }"#,
        );

        let entries = resolve_repo_entries(home.path()).unwrap();

        assert!(entries[0].pr_enabled);
    }

    #[test]
    fn pr_enabled_reads_false() {
        let home = tempfile::tempdir().unwrap();
        write_config(
            home.path(),
            r#"{ "repos": { "x/r": { "location": "~/c/x/r/main", "prEnabled": false } } }"#,
        );

        let entries = resolve_repo_entries(home.path()).unwrap();

        assert!(!entries[0].pr_enabled);
    }

    #[test]
    fn pr_enabled_of_another_type_is_an_error() {
        let home = tempfile::tempdir().unwrap();
        let config = write_config(
            home.path(),
            r#"{ "repos": { "x/r": { "location": "~/c/x/r/main", "prEnabled": "no" } } }"#,
        );

        let err = resolve_repo_entries(home.path()).unwrap_err();

        assert!(
            err.to_string().contains(&config.display().to_string()),
            "{err}"
        );
    }

    #[test]
    fn pr_poll_minutes_reads_an_integer() {
        let home = tempfile::tempdir().unwrap();
        write_config(
            home.path(),
            r#"{ "repos": { "a/b": { "prPollMinutes": 10 } } }"#,
        );

        let entries = resolve_repo_entries(home.path()).unwrap();

        assert_eq!(entries[0].pr_poll_minutes, Some(10));
    }

    #[test]
    fn pr_poll_minutes_defaults_to_none() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "repos": { "a/b": {} } }"#);

        let entries = resolve_repo_entries(home.path()).unwrap();

        assert_eq!(entries[0].pr_poll_minutes, None);
    }

    #[test]
    fn pr_poll_minutes_reads_zero_and_negatives() {
        let home = tempfile::tempdir().unwrap();

        for minutes in [0, -1] {
            let text = format!(r#"{{ "repos": {{ "a/b": {{ "prPollMinutes": {minutes} }} }} }}"#);
            write_config(home.path(), &text);

            let entries = resolve_repo_entries(home.path()).unwrap();

            assert_eq!(entries[0].pr_poll_minutes, Some(minutes), "{text}");
        }
    }

    #[test]
    fn pr_poll_minutes_of_another_type_is_an_error() {
        let home = tempfile::tempdir().unwrap();

        for value in [r#""10""#, "2.5"] {
            let text = format!(r#"{{ "repos": {{ "a/b": {{ "prPollMinutes": {value} }} }} }}"#);
            let config = write_config(home.path(), &text);

            let err = resolve_repo_entries(home.path()).unwrap_err();

            assert!(
                err.to_string().contains(&config.display().to_string()),
                "{value}: {err}"
            );
            assert!(err.reason.contains("prPollMinutes"), "{value}: {err}");
            assert!(err.reason.contains("a/b"), "{value}: {err}");
        }
    }

    #[test]
    fn repo_entries_ignore_unknown_fields() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "repos": { "a/b": { "foo": 1 } } }"#);

        let entries = resolve_repo_entries(home.path()).unwrap();

        let keys: Vec<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
        assert_eq!(keys, vec!["a/b"]);
    }

    #[test]
    fn repo_entries_keep_file_order() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "repos": { "z/a": {}, "a/z": {} } }"#);

        let entries = resolve_repo_entries(home.path()).unwrap();

        let keys: Vec<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
        assert_eq!(keys, vec!["z/a", "a/z"]);
    }

    #[test]
    fn missing_repos_is_empty() {
        let home = tempfile::tempdir().unwrap();

        assert_eq!(resolve_repo_entries(home.path()).unwrap(), vec![]);

        write_config(home.path(), "{}");
        assert_eq!(resolve_repo_entries(home.path()).unwrap(), vec![]);
    }

    #[test]
    fn old_repos_list_is_an_error() {
        let home = tempfile::tempdir().unwrap();
        let config = write_config(home.path(), r#"{ "repos": ["/x/y/main"] }"#);

        let err = resolve_repo_entries(home.path()).unwrap_err();

        assert!(
            err.to_string().contains(&config.display().to_string()),
            "{err}"
        );
        assert!(
            err.to_string()
                .contains("repos is a list; use an object keyed by org/repo, see the README"),
            "{err}"
        );
    }

    #[test]
    fn top_level_github_is_an_error() {
        let home = tempfile::tempdir().unwrap();
        let config = write_config(home.path(), r#"{ "repos": {}, "github": {} }"#);

        let err = resolve_repo_entries(home.path()).unwrap_err();

        assert!(
            err.to_string().contains(&config.display().to_string()),
            "{err}"
        );
        assert!(
            err.to_string()
                .contains("github moved into each repos entry"),
            "{err}"
        );
    }

    #[test]
    fn bad_repo_entries_are_errors() {
        let home = tempfile::tempdir().unwrap();

        for text in [
            r#"{ "repos": { "ab": {} } }"#,
            r#"{ "repos": { "a/b/c": {} } }"#,
            r#"{ "repos": { "a/b": { "github": "x" } } }"#,
            r#"{ "repos": { "a/b": { "location": "rel/path" } } }"#,
            r#"{ "repos": { "a/b": { "specDir": "" } } }"#,
            r#"{ "repos": { "a/b": { "specDir": "/abs" } } }"#,
            r#"{ "repos": { "a/b": { "specDir": "a/../b" } } }"#,
            r#"{ "repos": { "a/b": { "specDir": ".." } } }"#,
            r#"{ "repos": { "a/b": { "name": "" } } }"#,
            r#"{ "repos": { "a/b": { "name": "  " } } }"#,
            r#"{ "repos": { "a/b": { "name": 3 } } }"#,
            r#"{ "repos": { "a/b": 3 } }"#,
            r#"{ "repos": "x" }"#,
            "not json",
        ] {
            let config = write_config(home.path(), text);

            let err = resolve_repo_entries(home.path()).unwrap_err();

            assert!(
                err.to_string().contains(&config.display().to_string()),
                "{text}: {err}"
            );
        }
    }

    #[test]
    fn key_must_match_location() {
        let home = tempfile::tempdir().unwrap();
        write_config(
            home.path(),
            r#"{ "repos": { "a/b": { "location": "/x/c/d/main" } } }"#,
        );

        let err = resolve_repo_entries(home.path()).unwrap_err();

        assert!(err.reason.contains("a/b"), "{err}");
        assert!(err.reason.contains("c/d"), "{err}");
    }

    #[test]
    fn resolve_repos_lists_locations() {
        let home = tempfile::tempdir().unwrap();
        write_config(
            home.path(),
            r#"{ "repos": { "x/y": { "location": "/q/x/y/main" }, "a/b": {} } }"#,
        );

        let repos = resolve_repos(home.path()).unwrap();

        assert_eq!(
            repos,
            vec![
                PathBuf::from("/q/x/y/main"),
                home.path().join("Sources/a/b/main")
            ]
        );
    }

    #[test]
    fn github_user_is_read_and_trimmed() {
        let home = tempfile::tempdir().unwrap();

        assert_eq!(resolve_github_user(home.path()).unwrap(), None);

        for (text, expected) in [
            (r#"{ "githubUser": "octonato" }"#, Some("octonato")),
            (r#"{ "githubUser": " octonato " }"#, Some("octonato")),
            (r#"{ "githubUser": "  " }"#, None),
            (r#"{ "root": "/x" }"#, None),
        ] {
            write_config(home.path(), text);

            let user = resolve_github_user(home.path()).unwrap();

            assert_eq!(user.as_deref(), expected, "{text}");
        }
    }

    #[test]
    fn bad_github_user_is_an_error() {
        let home = tempfile::tempdir().unwrap();

        for text in [r#"{ "githubUser": 3 }"#, "not json"] {
            let config = write_config(home.path(), text);

            let err = resolve_github_user(home.path()).unwrap_err();

            assert!(
                err.to_string().contains(&config.display().to_string()),
                "{text}: {err}"
            );
        }
    }

    #[test]
    fn sign_in_hosts_default_to_empty() {
        let home = tempfile::tempdir().unwrap();

        let hosts = resolve_sign_in_hosts(home.path()).unwrap();
        assert_eq!(hosts, Vec::<String>::new());

        write_config(home.path(), r#"{ "root": "/x" }"#);
        let hosts = resolve_sign_in_hosts(home.path()).unwrap();
        assert_eq!(hosts, Vec::<String>::new());
    }

    #[test]
    fn sign_in_hosts_read_hosts_and_wildcards() {
        let home = tempfile::tempdir().unwrap();
        write_config(
            home.path(),
            r#"{ "githubSignInHosts": ["acme.Okta.com", "*.okta.com"] }"#,
        );

        let hosts = resolve_sign_in_hosts(home.path()).unwrap();

        assert_eq!(hosts, vec!["acme.okta.com", "*.okta.com"]);
    }

    #[test]
    fn bad_sign_in_hosts_are_errors() {
        let home = tempfile::tempdir().unwrap();

        for (value, entry) in [
            (r#""*.okta.com""#, r#""*.okta.com""#),
            ("[3]", "`3`"),
            (r#"["https://a.okta.com"]"#, r#""https://a.okta.com""#),
            (r#"["a.okta.com/x"]"#, r#""a.okta.com/x""#),
            (r#"["a.okta.com:443"]"#, r#""a.okta.com:443""#),
            (r#"["a b.com"]"#, r#""a b.com""#),
            (r#"["a..com"]"#, r#""a..com""#),
            (r#"[""]"#, r#""""#),
            (r#"["a.*.com"]"#, r#""a.*.com""#),
            (r#"["*okta.com"]"#, r#""*okta.com""#),
            (r#"["*."]"#, r#""*.""#),
        ] {
            let text = format!(r#"{{ "githubSignInHosts": {value} }}"#);
            let config = write_config(home.path(), &text);

            let err = resolve_sign_in_hosts(home.path()).unwrap_err();

            assert!(
                err.to_string().contains(&config.display().to_string()),
                "{text}: {err}"
            );
            assert!(err.reason.contains(entry), "{text}: {err}");
        }
    }

    #[test]
    fn allowed_hosts_default_to_empty() {
        let home = tempfile::tempdir().unwrap();

        let hosts = resolve_allowed_hosts(home.path()).unwrap();
        assert_eq!(hosts, Vec::<String>::new());

        write_config(home.path(), r#"{ "root": "/x" }"#);
        let hosts = resolve_allowed_hosts(home.path()).unwrap();
        assert_eq!(hosts, Vec::<String>::new());
    }

    #[test]
    fn allowed_hosts_are_read() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "allowedHosts": ["host.lima.internal"] }"#);

        let hosts = resolve_allowed_hosts(home.path()).unwrap();

        assert_eq!(hosts, vec!["host.lima.internal"]);
    }

    #[test]
    fn bad_allowed_hosts_are_errors() {
        let home = tempfile::tempdir().unwrap();

        for value in ["3", r#"[""]"#, r#"["a:1"]"#, r#"["a/b"]"#, "[1]"] {
            let text = format!(r#"{{ "allowedHosts": {value} }}"#);
            let config = write_config(home.path(), &text);

            let err = resolve_allowed_hosts(home.path()).unwrap_err();

            assert!(
                err.to_string().contains(&config.display().to_string()),
                "{text}: {err}"
            );
        }
    }

    #[test]
    fn terminal_wrapper_defaults_to_none() {
        let home = tempfile::tempdir().unwrap();

        assert_eq!(resolve_terminal_wrapper(home.path()).unwrap(), None);

        write_config(home.path(), r#"{ "root": "/x" }"#);
        assert_eq!(resolve_terminal_wrapper(home.path()).unwrap(), None);
    }

    #[test]
    fn terminal_wrapper_is_read() {
        let home = tempfile::tempdir().unwrap();

        write_config(home.path(), r#"{ "terminalWrapper": ["sb"] }"#);
        let wrapper = resolve_terminal_wrapper(home.path()).unwrap();
        assert_eq!(wrapper, Some(vec!["sb".to_string()]));

        write_config(
            home.path(),
            r#"{ "terminalWrapper": ["/bin/sb", "--vm", "a b"] }"#,
        );
        let wrapper = resolve_terminal_wrapper(home.path()).unwrap();
        assert_eq!(
            wrapper,
            Some(vec![
                "/bin/sb".to_string(),
                "--vm".to_string(),
                "a b".to_string()
            ])
        );
    }

    #[test]
    fn bad_terminal_wrapper_is_an_error() {
        let home = tempfile::tempdir().unwrap();

        for value in [
            "[]",
            r#"[""]"#,
            r#"["sb", ""]"#,
            r#""sb""#,
            "[1]",
            "{}",
            "3",
        ] {
            let text = format!(r#"{{ "terminalWrapper": {value} }}"#);
            let config = write_config(home.path(), &text);

            let err = resolve_terminal_wrapper(home.path()).unwrap_err();

            assert!(
                err.to_string().contains(&config.display().to_string()),
                "{text}: {err}"
            );
            assert!(err.to_string().contains("terminalWrapper"), "{text}: {err}");
        }

        let config = write_config(home.path(), "not json");
        let err = resolve_terminal_wrapper(home.path()).unwrap_err();
        assert!(
            err.to_string().contains(&config.display().to_string()),
            "{err}"
        );
    }

    #[test]
    fn bad_terminal_wrapper_does_not_break_port() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "port": 9000, "terminalWrapper": [] }"#);

        let port = resolve_port_with(home.path(), None).unwrap();

        assert_eq!(port, 9000);
    }

    #[test]
    fn bad_sign_in_hosts_do_not_break_port() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{ "port": 9000, "githubSignInHosts": 3 }"#);

        let port = resolve_port_with(home.path(), None).unwrap();

        assert_eq!(port, 9000);
    }

    #[test]
    fn bad_repos_does_not_break_root_port_or_github_user() {
        let home = tempfile::tempdir().unwrap();
        write_config(
            home.path(),
            r#"{ "root": "/x/y", "port": 9000, "githubUser": "octonato", "repos": { "a/b": { "specDir": ".." } }, "github": 3 }"#,
        );

        let root = resolve(home.path()).unwrap();
        assert_eq!(root, PathBuf::from("/x/y"));

        let port = resolve_port_with(home.path(), None).unwrap();
        assert_eq!(port, 9000);

        let user = resolve_github_user(home.path()).unwrap();
        assert_eq!(user.as_deref(), Some("octonato"));
    }
}
