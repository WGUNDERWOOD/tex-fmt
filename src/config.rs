//! Read arguments from a config file

use crate::args::OptionArgs;
use dirs::config_dir;
use std::env::current_dir;
use std::fs::{metadata, read_to_string};
use std::path::PathBuf;

/// Config file name
const CONFIG: &str = "tex-fmt.toml";

/// Try finding a config file in various sources
fn resolve_config_path(args: &OptionArgs) -> Option<PathBuf> {
    // Do not read config file
    if args.noconfig == Some(true) {
        return None;
    }
    // Named path passed as cli arg
    if args.config.is_some() {
        return args.config.clone();
    }
    // Config file in current directory
    if let Ok(mut config) = current_dir() {
        config.push(CONFIG);
        if config.exists() {
            return Some(config);
        }
    }
    // Config file at git repository root
    if let Some(mut config) = find_git_root() {
        config.push(CONFIG);
        if config.exists() {
            return Some(config);
        }
    }
    // Config file in user home config directory
    if let Some(mut config) = config_dir() {
        config.push("tex-fmt");
        config.push(CONFIG);
        if config.exists() {
            return Some(config);
        }
    }
    None
}

/// Get the git repository root directory
fn find_git_root() -> Option<PathBuf> {
    let mut depth = 0;
    let mut current_dir = current_dir().unwrap();
    while depth < 100 {
        depth += 1;
        if metadata(current_dir.join(".git")).is_ok_and(|m| m.is_dir()) {
            return Some(current_dir);
        }
        if !current_dir.pop() {
            break;
        }
    }
    None
}

/// A config file path with a message describing why it could not be used
pub type ConfigError = (PathBuf, String);

/// Read content from a config file path
///
/// # Errors
///
/// This function returns an error if the config file cannot be read.
pub fn get_config(
    args: &OptionArgs,
) -> Result<Option<(PathBuf, String)>, ConfigError> {
    let Some(path) = resolve_config_path(args) else {
        return Ok(None);
    };
    match read_to_string(&path) {
        Ok(config) => Ok(Some((path, config))),
        Err(e) => Err((path, format!("Could not read config file: {e}"))),
    }
}

/// Parse arguments from a config file path
///
/// # Errors
///
/// This function returns an error if the config file is not valid TOML, or
/// if any option has a value of the wrong type.
pub fn get_config_args(
    config: Option<(PathBuf, String)>,
) -> Result<Option<OptionArgs>, ConfigError> {
    let Some((path, config)) = config else {
        return Ok(None);
    };
    match toml::from_str::<OptionArgs>(&config) {
        Ok(mut args) => {
            args.config = Some(path);
            Ok(Some(args))
        }
        Err(e) => {
            let e = e.to_string();
            Err((
                path,
                format!("Could not parse config file: {}", e.trim_end()),
            ))
        }
    }
}
