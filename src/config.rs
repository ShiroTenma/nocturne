use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub discord_token: String,
    pub ytdlp_path: PathBuf,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let discord_token =
            env::var("DISCORD_TOKEN").map_err(|_| ConfigError::MissingEnv("DISCORD_TOKEN"))?;

        if discord_token.trim().is_empty() {
            return Err(ConfigError::MissingEnv("DISCORD_TOKEN"));
        }

        let ytdlp_path = env::var("YTDLP_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("yt-dlp"));

        Ok(Self {
            discord_token,
            ytdlp_path,
        })
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("missing required environment variable: {0}")]
    MissingEnv(&'static str),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_error_display_is_clear() {
        let err = ConfigError::MissingEnv("DISCORD_TOKEN");
        assert_eq!(
            err.to_string(),
            "missing required environment variable: DISCORD_TOKEN"
        );
    }
}
