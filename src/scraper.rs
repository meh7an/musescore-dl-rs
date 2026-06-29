use anyhow::{anyhow, Context, Result};
use scraper::{Html, Selector};

use crate::types::{Score, SearchResult};

/// Extracts the raw JSON value stored in the `div.js-store[data-content]` attribute
/// of a MuseScore HTML page and returns the `store.page.data` sub-object.
fn extract_page_data(html: &str) -> Result<serde_json::Value> {
    let document = Html::parse_document(html);
    let selector = Selector::parse("div.js-store")
        .map_err(|e| anyhow!("failed to parse js-store selector: {e:?}"))?;

    let element = document
        .select(&selector)
        .next()
        .ok_or_else(|| anyhow!("js-store div not found in page"))?;

    let raw = element
        .value()
        .attr("data-content")
        .ok_or_else(|| anyhow!("data-content attribute missing on js-store div"))?;

    let value: serde_json::Value =
        serde_json::from_str(raw).context("failed to parse js-store JSON")?;

    value
        .pointer("/store/page/data")
        .cloned()
        .ok_or_else(|| anyhow!("path /store/page/data not found in js-store JSON"))
}

/// Parses a MuseScore search results page and returns all listed scores.
pub fn extract_scores(html: &str) -> Result<Vec<Score>> {
    let data = extract_page_data(html)?;

    let result: SearchResult = serde_json::from_value(data)
        .context("failed to deserialize scores from js-store data")?;

    Ok(result.scores)
}

/// Parses a single MuseScore score page and returns its Score.
pub fn extract_single_score(html: &str) -> Result<Score> {
    let data = extract_page_data(html)?;

    let score_value = data
        .get("score")
        .cloned()
        .ok_or_else(|| anyhow!("field 'score' not found in js-store page data"))?;

    serde_json::from_value(score_value).context("failed to deserialize Score from js-store data")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_html(data_content: &str) -> String {
        format!(
            r#"<!DOCTYPE html><html><body>
            <div class="js-store" data-content='{data_content}'></div>
            </body></html>"#
        )
    }

    fn search_data_content(scores_json: &str) -> String {
        format!(
            r#"{{"store":{{"page":{{"data":{{"scores":{scores_json}}}}}}}}}"#
        )
    }

    fn single_score_data_content(score_json: &str) -> String {
        format!(
            r#"{{"store":{{"page":{{"data":{{"score":{score_json}}}}}}}}}"#
        )
    }

    const SCORE_JSON: &str = r#"{
        "title": "Für Elise",
        "description": "Beethoven",
        "id": 111,
        "user": {"id": 42},
        "pages_count": 2,
        "url": "https://musescore.com/user/42/scores/111",
        "is_official": false
    }"#;

    #[test]
    fn extract_scores_returns_correct_count() {
        let scores_json = format!("[{SCORE_JSON}]");
        let html = make_html(&search_data_content(&scores_json));
        let scores = extract_scores(&html).expect("extract_scores failed");
        assert_eq!(scores.len(), 1);
        assert_eq!(scores[0].id, 111);
    }

    #[test]
    fn extract_single_score_populates_all_fields() {
        let html = make_html(&single_score_data_content(SCORE_JSON));
        let score = extract_single_score(&html).expect("extract_single_score failed");
        assert_eq!(score.id, 111);
        assert_eq!(score.user.id, 42);
        assert_eq!(score.pages_count, 2);
        assert!(!score.is_official);
        assert_eq!(score.url, "https://musescore.com/user/42/scores/111");
    }

    #[test]
    fn missing_js_store_div_returns_err() {
        let html = "<html><body><p>nothing here</p></body></html>";
        assert!(extract_scores(html).is_err());
    }

    #[test]
    fn missing_score_field_returns_err() {
        let html = make_html(r#"{"store":{"page":{"data":{"other":"value"}}}}"#);
        assert!(extract_single_score(&html).is_err());
    }
}
