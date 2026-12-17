use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::process::Command;

use super::{ResolvedTrack, SourceError, ValidatedQuery};

#[derive(Debug, Clone)]
pub struct YtDlpResolver {
    program: PathBuf,
    timeout: Duration,
    http_client: reqwest::Client,
}

impl YtDlpResolver {
    pub fn new(program: PathBuf, http_client: reqwest::Client) -> Self {
        Self {
            program,
            timeout: Duration::from_secs(20),
            http_client,
        }
    }

    pub fn http_client(&self) -> &reqwest::Client {
        &self.http_client
    }

    pub async fn resolve(&self, query: &ValidatedQuery) -> Result<ResolvedTrack, SourceError> {
        let arg = query.clone().into_resolver_arg();
        let mut command = Command::new(&self.program);
        command
            .arg("--no-playlist")
            .arg("--no-download")
            .arg("--dump-single-json")
            .arg("--no-warnings")
            .arg("--no-progress")
            .arg("--format")
            .arg("bestaudio/best")
            .arg("--")
            .arg(&arg)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let output = tokio::time::timeout(self.timeout, command.output())
            .await
            .map_err(|_| SourceError::Timeout)?
            .map_err(|e| SourceError::Resolver(format!("failed to start yt-dlp: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let message = summarize_stderr(&stderr);
            return Err(SourceError::Resolver(message));
        }

        let info: YtDlpInfo = serde_json::from_slice(&output.stdout)
            .map_err(|e| SourceError::Resolver(format!("invalid yt-dlp output: {e}")))?;

        let stream_url = info
            .url
            .filter(|u| !u.trim().is_empty())
            .ok_or(SourceError::NoResults)?;

        // Validate the resolved stream URL before handing it to the player.
        super::validate_url(&stream_url)?;

        let title = info
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| "Unknown title".to_owned());
        let webpage_url = info.webpage_url.filter(|u| !u.trim().is_empty());
        let duration = info.duration.and_then(|d| {
            if d.is_finite() && d >= 0.0 {
                Some(Duration::from_secs_f64(d))
            } else {
                None
            }
        });

        Ok(ResolvedTrack {
            title,
            webpage_url,
            stream_url,
            duration,
        })
    }
}

#[derive(Debug, Deserialize)]
struct YtDlpInfo {
    title: Option<String>,
    #[serde(default)]
    webpage_url: Option<String>,
    url: Option<String>,
    duration: Option<f64>,
}

fn summarize_stderr(stderr: &str) -> String {
    let line = stderr
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("unknown yt-dlp error");

    // Keep the message short and avoid dumping noisy output.
    const MAX: usize = 240;
    if line.len() > MAX {
        format!("{}...", &line[..MAX])
    } else {
        line.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_stderr_uses_last_non_empty_line() {
        let input = "WARNING: something\nERROR: actual failure\n\n";
        assert_eq!(summarize_stderr(input), "ERROR: actual failure");
    }

    #[test]
    fn summarize_stderr_handles_empty() {
        assert_eq!(summarize_stderr(""), "unknown yt-dlp error");
    }
}
