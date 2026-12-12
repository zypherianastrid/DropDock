use std::time::Duration;

use serde::Deserialize;

use crate::error::EngineError;

/// Metadata extracted from a GitHub Releases `/releases/latest` response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubReleaseInfo {
    pub tag_name: String,
    pub version: String,
    pub notes: Option<String>,
    pub html_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubLatestApiPayload {
    tag_name: String,
    body: Option<String>,
    html_url: String,
}

fn normalize_version_str(raw: &str) -> String {
    raw.trim().trim_start_matches(['v', 'V']).to_owned()
}

fn parse_semver_triplet(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = normalize_version_str(raw);
    let core = cleaned.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` when `latest` represents a strictly higher semver than `current`.
pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    match (parse_semver_triplet(current), parse_semver_triplet(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Parses raw GitHub `/releases/latest` JSON into a normalized [`GithubReleaseInfo`].
pub fn parse_github_release_json(json_str: &str) -> Result<GithubReleaseInfo, EngineError> {
    let parsed: GithubLatestApiPayload = serde_json::from_str(json_str)
        .map_err(|err| EngineError::InvalidInput(format!("invalid release metadata JSON: {err}")))?;
    let version = normalize_version_str(&parsed.tag_name);
    if parse_semver_triplet(&version).is_none() {
        return Err(EngineError::InvalidInput(format!(
            "release tag '{}' is not a valid semver version",
            parsed.tag_name
        )));
    }
    let notes = parsed
        .body
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    Ok(GithubReleaseInfo {
        tag_name: parsed.tag_name,
        version,
        notes,
        html_url: parsed.html_url,
    })
}

/// Fetches the latest published release metadata directly from the GitHub Releases API.
pub async fn fetch_latest_github_release(
    owner: &str,
    repo: &str,
) -> Result<GithubReleaseInfo, EngineError> {
    let url = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
    let client = reqwest::Client::builder()
        .user_agent(format!("DropDock/{}", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|err| EngineError::Io(err.to_string()))?;

    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|err| EngineError::Io(err.to_string()))?
        .error_for_status()
        .map_err(|err| EngineError::Io(err.to_string()))?;

    let body = resp
        .text()
        .await
        .map_err(|err| EngineError::Io(err.to_string()))?;
    parse_github_release_json(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_release_and_compares_semver() {
        let json = r#"{
            "tag_name": "v1.3.0",
            "body": "  - Confirmation mini window\n  - Link Grabber  ",
            "html_url": "https://github.com/zypherianastrid/DropDock/releases/tag/v1.3.0"
        }"#;
        let info = parse_github_release_json(json).expect("parses GitHub release JSON");
        assert_eq!(info.tag_name, "v1.3.0");
        assert_eq!(info.version, "1.3.0");
        assert!(info.notes.as_deref().is_some_and(|n| n.contains("Link Grabber")));

        assert!(!is_newer_semver("1.3.0", "v1.3.0"));
        assert!(!is_newer_semver("1.3.0", "1.2.1"));
        assert!(is_newer_semver("1.2.1", "v1.3.0"));
        assert!(is_newer_semver("1.3.0", "1.3.1"));
    }

    #[test]
    fn rejects_invalid_release_tag_or_malformed_json() {
        assert!(parse_github_release_json("not-json").is_err());
        assert!(
            parse_github_release_json(
                r#"{"tag_name":"nightly","body":null,"html_url":"https://example.com"}"#
            )
            .is_err()
        );
    }
}
