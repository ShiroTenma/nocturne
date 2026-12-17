pub mod ytdlp;

use std::time::Duration;

use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackRequest {
    pub query: String,
    pub requested_by: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTrack {
    pub title: String,
    pub webpage_url: Option<String>,
    pub stream_url: String,
    pub duration: Option<Duration>,
}

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("empty query")]
    EmptyQuery,
    #[error("query is too long")]
    QueryTooLong,
    #[error("query must not start with '-'")]
    OptionLikeQuery,
    #[error("query contains unsupported control characters")]
    InvalidCharacters,
    #[error("unsupported URL scheme; only http and https are allowed")]
    UnsupportedScheme,
    #[error("local file paths are not allowed")]
    LocalPathNotAllowed,
    #[error("URL host is not allowed")]
    HostNotAllowed,
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    #[error("source resolver timed out")]
    Timeout,
    #[error("source resolver failed: {0}")]
    Resolver(String),
    #[error("no results found")]
    NoResults,
}

pub fn validate_query(raw: &str) -> Result<ValidatedQuery, SourceError> {
    let query = raw.trim();
    if query.is_empty() {
        return Err(SourceError::EmptyQuery);
    }
    if query.len() > 500 {
        return Err(SourceError::QueryTooLong);
    }
    if query.chars().any(|c| c == '\n' || c == '\r' || c == '\0') {
        return Err(SourceError::InvalidCharacters);
    }

    if looks_like_url(query) {
        let url = validate_url(query)?;
        return Ok(ValidatedQuery::Url(url));
    }

    if query.starts_with('-') {
        return Err(SourceError::OptionLikeQuery);
    }
    if looks_like_local_path(query) {
        return Err(SourceError::LocalPathNotAllowed);
    }

    Ok(ValidatedQuery::Search(query.to_owned()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedQuery {
    Url(Url),
    Search(String),
}

impl ValidatedQuery {
    pub fn into_resolver_arg(self) -> String {
        match self {
            Self::Url(url) => url.to_string(),
            Self::Search(query) => format!("ytsearch1:{query}"),
        }
    }
}

fn looks_like_url(input: &str) -> bool {
    if input.starts_with("http://") || input.starts_with("https://") || input.starts_with("file://")
    {
        return true;
    }
    // Treat any "scheme://" input as a URL so we can reject unsupported schemes explicitly.
    if let Some((scheme, _)) = input.split_once("://") {
        let scheme = scheme.trim();
        return !scheme.is_empty()
            && scheme.chars().all(|c| {
                c.is_ascii_alphabetic() || c.is_ascii_digit() || c == '+' || c == '-' || c == '.'
            });
    }
    false
}

fn looks_like_local_path(input: &str) -> bool {
    let bytes = input.as_bytes();
    if input.starts_with('/') || input.starts_with('\\') {
        return true;
    }
    if input.starts_with("./")
        || input.starts_with(".\\")
        || input.starts_with("../")
        || input.starts_with("..\\")
    {
        return true;
    }
    // Windows drive path like C:\ or C:/
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

fn validate_url(raw: &str) -> Result<Url, SourceError> {
    if raw.starts_with("file://") {
        return Err(SourceError::LocalPathNotAllowed);
    }

    let url = Url::parse(raw).map_err(|e| SourceError::InvalidUrl(e.to_string()))?;

    match url.scheme() {
        "http" | "https" => {}
        "file" => return Err(SourceError::LocalPathNotAllowed),
        _ => return Err(SourceError::UnsupportedScheme),
    }

    let host = url.host_str().ok_or(SourceError::HostNotAllowed)?;
    if is_disallowed_host(host) {
        return Err(SourceError::HostNotAllowed);
    }

    // Reject URLs with embedded credentials to avoid accidental leakage.
    if !url.username().is_empty() || url.password().is_some() {
        return Err(SourceError::HostNotAllowed);
    }

    Ok(url)
}

fn is_disallowed_host(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return true;
    }

    let blocked_names = [
        "localhost",
        "localhost.localdomain",
        "ip6-localhost",
        "ip6-loopback",
    ];
    if blocked_names.contains(&host.as_str()) {
        return true;
    }
    if host.ends_with(".localhost") || host.ends_with(".local") || host.ends_with(".internal") {
        return true;
    }

    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return is_disallowed_ip(ip);
    }

    // Also catch IPv6 literals in brackets that Url may expose without brackets.
    if let Some(stripped) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        if let Ok(ip) = stripped.parse::<std::net::IpAddr>() {
            return is_disallowed_ip(ip);
        }
    }

    false
}

fn is_disallowed_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4 == std::net::Ipv4Addr::new(100, 64, 0, 0) // coarse; full /10 below
                || is_cgnat_v4(v4)
                || is_benchmarking_v4(v4)
                || is_reserved_v4(v4)
        }
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || is_unique_local_v6(v6)
                || is_link_local_v6(v6)
                || is_ipv4_mapped_disallowed(v6)
        }
    }
}

fn is_cgnat_v4(v4: std::net::Ipv4Addr) -> bool {
    let [a, b, ..] = v4.octets();
    a == 100 && (64..=127).contains(&b)
}

fn is_benchmarking_v4(v4: std::net::Ipv4Addr) -> bool {
    let [a, b, ..] = v4.octets();
    a == 198 && (18..=19).contains(&b)
}

fn is_reserved_v4(v4: std::net::Ipv4Addr) -> bool {
    let [a, ..] = v4.octets();
    a >= 240
}

fn is_unique_local_v6(v6: std::net::Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xfe00) == 0xfc00
}

fn is_link_local_v6(v6: std::net::Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xffc0) == 0xfe80
}

fn is_ipv4_mapped_disallowed(v6: std::net::Ipv6Addr) -> bool {
    if let Some(v4) = v6.to_ipv4_mapped() {
        return is_disallowed_ip(std::net::IpAddr::V4(v4));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_https_url() {
        let q = validate_query("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        assert!(matches!(q, ValidatedQuery::Url(_)));
    }

    #[test]
    fn accepts_search_query() {
        let q = validate_query("lofi hip hop").unwrap();
        assert_eq!(q.into_resolver_arg(), "ytsearch1:lofi hip hop");
    }

    #[test]
    fn rejects_empty_query() {
        assert!(matches!(
            validate_query("   "),
            Err(SourceError::EmptyQuery)
        ));
    }

    #[test]
    fn rejects_option_like_query() {
        assert!(matches!(
            validate_query("-o /tmp/out"),
            Err(SourceError::OptionLikeQuery)
        ));
    }

    #[test]
    fn rejects_file_scheme() {
        assert!(matches!(
            validate_query("file:///etc/passwd"),
            Err(SourceError::LocalPathNotAllowed)
        ));
    }

    #[test]
    fn rejects_localhost_url() {
        assert!(matches!(
            validate_query("http://localhost:8080/secret"),
            Err(SourceError::HostNotAllowed)
        ));
    }

    #[test]
    fn rejects_private_ip_url() {
        assert!(matches!(
            validate_query("http://192.168.1.10/audio.mp3"),
            Err(SourceError::HostNotAllowed)
        ));
    }

    #[test]
    fn rejects_loopback_ip_url() {
        assert!(matches!(
            validate_query("http://127.0.0.1/audio.mp3"),
            Err(SourceError::HostNotAllowed)
        ));
    }

    #[test]
    fn rejects_unsupported_scheme() {
        assert!(matches!(
            validate_query("ftp://example.com/file.mp3"),
            Err(SourceError::UnsupportedScheme)
        ));
    }

    #[test]
    fn rejects_newline_in_query() {
        assert!(matches!(
            validate_query("hello\nworld"),
            Err(SourceError::InvalidCharacters)
        ));
    }

    #[test]
    fn rejects_windows_drive_path() {
        assert!(matches!(
            validate_query(r"C:\music\track.mp3"),
            Err(SourceError::LocalPathNotAllowed)
        ));
    }

    #[test]
    fn rejects_unix_absolute_path() {
        assert!(matches!(
            validate_query("/etc/passwd"),
            Err(SourceError::LocalPathNotAllowed)
        ));
    }
}
