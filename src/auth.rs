use anyhow::{anyhow, Context, Result};
use once_cell::sync::OnceCell;
use regex::Regex;
use scraper::{Html, Selector};

static AUTH_HEADERS: OnceCell<AuthHeaders> = OnceCell::new();

#[derive(Debug, Clone)]
pub struct AuthHeaders {
    pub mp3: String,
    pub sheet: String,
}

/// Extracts the two 40-character API keys from a MuseScore JS bundle.
/// The last two matches of `[a-zA-Z0-9]{40}` in the script body are the keys,
/// in order: mp3 key first, sheet key second.
pub fn extract_auth_keys(script_text: &str) -> Result<AuthHeaders> {
    let re = Regex::new(r"[a-zA-Z0-9]{40}").expect("hardcoded regex is valid");
    let matches: Vec<&str> = re.find_iter(script_text).map(|m| m.as_str()).collect();

    if matches.len() < 2 {
        return Err(anyhow!(
            "expected at least 2 forty-character API keys in JS bundle, found {}",
            matches.len()
        ));
    }

    let last_two = &matches[matches.len() - 2..];

    Ok(AuthHeaders {
        mp3: last_two[0].to_owned(),
        sheet: last_two[1].to_owned(),
    })
}

/// Fetches the MuseScore embed page for a score, scrapes the last script tag's src,
/// downloads that JS bundle, and extracts the two API keys from it.
pub async fn fetch_auth_headers(
    user_id: u64,
    score_id: u64,
    client: &reqwest::Client,
) -> Result<AuthHeaders> {
    let embed_url = format!(
        "https://musescore.com/user/{user_id}/scores/{score_id}/embed"
    );

    let embed_html = client
        .get(&embed_url)
        .send()
        .await
        .context("failed to fetch embed page")?
        .text()
        .await
        .context("failed to read embed page body")?;

    let script_url = extract_last_script_src(&embed_html)
        .context("failed to find script src in embed page")?;

    let script_text = client
        .get(&script_url)
        .send()
        .await
        .context("failed to fetch JS bundle")?
        .text()
        .await
        .context("failed to read JS bundle body")?;

    extract_auth_keys(&script_text).context("failed to extract auth keys from JS bundle")
}

/// Returns cached auth headers, fetching them once on first call.
pub async fn get_auth_headers(
    user_id: u64,
    score_id: u64,
    client: &reqwest::Client,
) -> Result<AuthHeaders> {
    if let Some(headers) = AUTH_HEADERS.get() {
        return Ok(headers.clone());
    }

    let headers = fetch_auth_headers(user_id, score_id, client).await?;
    // If another task beat us to it, the set will fail — that is fine; we use get().
    let _ = AUTH_HEADERS.set(headers);

    Ok(AUTH_HEADERS.get().expect("just set above").clone())
}

fn extract_last_script_src(html: &str) -> Result<String> {
    let document = Html::parse_document(html);
    let selector = Selector::parse("script[src]")
        .map_err(|e| anyhow!("failed to parse script selector: {e:?}"))?;

    document
        .select(&selector)
        .next_back()
        .and_then(|el| el.value().attr("src"))
        .map(|src| src.to_owned())
        .ok_or_else(|| anyhow!("no <script src> tags found in embed page"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_auth_keys_finds_last_two_keys() {
        // Simulate a JS bundle with some noise and two 40-char keys at the end.
        let key_mp3 = "a".repeat(40);
        let key_sheet = "b".repeat(40);
        let script = format!(
            r#"var x="{noise}";var mp3="{key_mp3}";var sheet="{key_sheet}";"#,
            noise = "c".repeat(40),
            key_mp3 = key_mp3,
            key_sheet = key_sheet,
        );

        let headers = extract_auth_keys(&script).expect("should find two keys");
        assert_eq!(headers.mp3, key_mp3);
        assert_eq!(headers.sheet, key_sheet);
    }

    #[test]
    fn extract_auth_keys_errors_on_too_few_matches() {
        let script = format!(r#"var x="{}";"#, "a".repeat(40));
        assert!(extract_auth_keys(&script).is_err());
    }

    #[test]
    fn extract_auth_keys_errors_on_empty_script() {
        assert!(extract_auth_keys("").is_err());
    }

    #[test]
    fn extract_last_script_src_finds_last_tag() {
        let html = r#"<html><body>
            <script src="/first.js"></script>
            <script src="/second.js"></script>
            <script src="/bundle.js"></script>
        </body></html>"#;

        let src = extract_last_script_src(html).expect("should find script src");
        assert_eq!(src, "/bundle.js");
    }

    #[test]
    fn extract_last_script_src_errors_when_no_scripts() {
        let html = "<html><body><p>nothing</p></body></html>";
        assert!(extract_last_script_src(html).is_err());
    }
}
