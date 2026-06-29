use anyhow::{anyhow, Context, Result};
use futures::future::join_all;

use crate::auth::AuthHeaders;

/// Fetches the SVG URL for a single score page from the jmuse API.
/// Returns `None` if the API responds with a non-200 status (page unavailable).
async fn get_page_url(
    client: &reqwest::Client,
    score_id: u64,
    page: u32,
    auth: &AuthHeaders,
) -> Result<Option<String>> {
    let url = reqwest::Url::parse_with_params(
        "https://musescore.com/api/jmuse",
        &[
            ("id", score_id.to_string()),
            ("index", page.to_string()),
            ("type", "img".to_owned()),
            ("v2", "1".to_owned()),
        ],
    )
    .context("failed to build jmuse page URL")?;

    let res = client
        .get(url)
        .header("Authorization", &auth.sheet)
        .send()
        .await
        .context("failed to send jmuse page request")?;

    if !res.status().is_success() {
        return Ok(None);
    }

    let body: serde_json::Value = res.json().await.context("failed to parse jmuse page response")?;

    let url = body
        .pointer("/info/url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("field /info/url missing in jmuse response"))?
        .to_owned();

    Ok(Some(url))
}

/// Fetches the MP3 URL for a score from the jmuse API.
/// Returns an error if the API responds with a non-200 status (audio unavailable).
pub async fn get_mp3_url(
    client: &reqwest::Client,
    score_id: u64,
    auth: &AuthHeaders,
) -> Result<String> {
    let url = reqwest::Url::parse_with_params(
        "https://musescore.com/api/jmuse",
        &[
            ("id", score_id.to_string()),
            ("index", "0".to_owned()),
            ("type", "mp3".to_owned()),
            ("v2", "1".to_owned()),
        ],
    )
    .context("failed to build jmuse mp3 URL")?;

    let res = client
        .get(url)
        .header("Authorization", &auth.mp3)
        .send()
        .await
        .context("failed to send jmuse mp3 request")?;

    if !res.status().is_success() {
        return Err(anyhow!(
            "MP3 not available for this score (status {})",
            res.status()
        ));
    }

    let body: serde_json::Value = res.json().await.context("failed to parse jmuse mp3 response")?;

    body.pointer("/info/url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_owned())
        .ok_or_else(|| anyhow!("field /info/url missing in jmuse mp3 response"))
}

/// Fetches all page SVG URLs for a score concurrently.
/// Pages where the API returns a non-200 are silently skipped.
pub async fn fetch_all_page_urls(
    client: &reqwest::Client,
    score_id: u64,
    n_pages: u32,
    auth: &AuthHeaders,
) -> Result<Vec<String>> {
    let futures: Vec<_> = (0..n_pages)
        .map(|page| get_page_url(client, score_id, page, auth))
        .collect();

    let results = join_all(futures).await;

    let mut urls = Vec::with_capacity(n_pages as usize);
    for result in results {
        match result? {
            Some(url) => urls.push(url),
            None => eprintln!("warning: page URL unavailable, skipping"),
        }
    }

    Ok(urls)
}

/// Downloads the raw bytes from a URL.
pub async fn download_bytes(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let bytes = client
        .get(url)
        .send()
        .await
        .context("failed to send download request")?
        .bytes()
        .await
        .context("failed to read download response body")?;

    Ok(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_auth() -> AuthHeaders {
        AuthHeaders {
            mp3: "mp3key".to_owned(),
            sheet: "sheetkey".to_owned(),
        }
    }

    #[test]
    fn auth_headers_clone_correctly() {
        let auth = make_auth();
        let cloned = auth.clone();
        assert_eq!(cloned.mp3, "mp3key");
        assert_eq!(cloned.sheet, "sheetkey");
    }

    #[test]
    fn jmuse_url_builds_correctly() {
        let url = reqwest::Url::parse_with_params(
            "https://musescore.com/api/jmuse",
            &[("id", "123"), ("index", "0"), ("type", "img"), ("v2", "1")],
        )
        .unwrap();
        assert!(url.as_str().contains("id=123"));
        assert!(url.as_str().contains("type=img"));
    }

    #[test]
    fn jmuse_response_url_parsed_from_json() {
        let body = serde_json::json!({
            "info": { "url": "https://cdn.musescore.com/page/1.svg" }
        });
        let url = body
            .pointer("/info/url")
            .and_then(|v| v.as_str())
            .map(|s| s.to_owned());
        assert_eq!(url, Some("https://cdn.musescore.com/page/1.svg".to_owned()));
    }

    #[test]
    fn jmuse_response_missing_url_returns_none() {
        let body = serde_json::json!({ "info": {} });
        let url = body.pointer("/info/url").and_then(|v| v.as_str());
        assert!(url.is_none());
    }
}
