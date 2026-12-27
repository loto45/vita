use std::env;

use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};

use crate::error::PluginError;

#[must_use]
pub fn github_token() -> Option<String> {
    env::var("GITHUB_TOKEN")
        .ok()
        .or_else(|| env::var("GH_TOKEN").ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[must_use]
pub fn is_github_api_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed == "https://api.github.com" || trimmed.starts_with("https://api.github.com/")
}

pub fn github_get(client: &Client, url: &str) -> Result<Response, PluginError> {
    let mut request = client.get(url);
    let mut has_token = false;

    if is_github_api_url(url) {
        request = request
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(token) = github_token() {
            request = request.bearer_auth(token);
            has_token = true;
        }
    }

    let response = request.send()?;
    let status = response.status();
    if status == StatusCode::TOO_MANY_REQUESTS
        || (status == StatusCode::FORBIDDEN
            && response
                .headers()
                .get("x-ratelimit-remaining")
                .and_then(|value| value.to_str().ok())
                == Some("0"))
    {
        return Err(PluginError::GitHubRateLimited { has_token });
    }

    Ok(response.error_for_status()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_only_official_github_api_origin() {
        assert!(is_github_api_url(
            "https://api.github.com/repos/loto45/vita/releases/latest"
        ));
        assert!(is_github_api_url("https://api.github.com"));
        assert!(!is_github_api_url("https://api.github.com.evil.test/repos"));
        assert!(!is_github_api_url("http://api.github.com/repos"));
        assert!(!is_github_api_url("https://nodejs.org/dist/index.json"));
    }
}
