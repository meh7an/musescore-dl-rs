use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct User {
    pub id: u64,
}

#[derive(Debug, Deserialize)]
pub struct Score {
    pub title: String,
    #[allow(dead_code)]
    pub description: String,
    pub id: u64,
    pub user: User,
    pub pages_count: u32,
    pub url: String,
    pub is_official: bool,
}

impl Score {
    pub fn clean_title(&self) -> String {
        self.title
            .replace("[b]", "")
            .replace("[/b]", "")
            .trim()
            .to_owned()
    }
}

#[derive(Debug, Deserialize)]
pub struct SearchResult {
    pub scores: Vec<Score>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCORE_FIXTURE: &str = r#"{
        "title": "[b]Für Elise[/b]",
        "description": "A classic Beethoven piece.",
        "id": 123456,
        "user": { "id": 789 },
        "pages_count": 3,
        "url": "https://musescore.com/user/789/scores/123456",
        "is_official": false
    }"#;

    const SEARCH_FIXTURE: &str = r#"{
        "scores": [
            {
                "title": "Für Elise",
                "description": "A classic Beethoven piece.",
                "id": 123456,
                "user": { "id": 789 },
                "pages_count": 3,
                "url": "https://musescore.com/user/789/scores/123456",
                "is_official": false
            },
            {
                "title": "[b]Moonlight Sonata[/b]",
                "description": "Op. 27 No. 2.",
                "id": 654321,
                "user": { "id": 789 },
                "pages_count": 5,
                "url": "https://musescore.com/user/789/scores/654321",
                "is_official": true
            }
        ]
    }"#;

    #[test]
    fn score_deserializes_from_json() {
        let score: Score = serde_json::from_str(SCORE_FIXTURE).expect("failed to deserialize Score");
        assert_eq!(score.id, 123456);
        assert_eq!(score.user.id, 789);
        assert_eq!(score.pages_count, 3);
        assert!(!score.is_official);
    }

    #[test]
    fn score_clean_title_strips_bold_tags() {
        let score: Score = serde_json::from_str(SCORE_FIXTURE).expect("failed to deserialize Score");
        assert_eq!(score.clean_title(), "Für Elise");
    }

    #[test]
    fn search_result_deserializes_all_scores() {
        let result: SearchResult =
            serde_json::from_str(SEARCH_FIXTURE).expect("failed to deserialize SearchResult");
        assert_eq!(result.scores.len(), 2);
        assert_eq!(result.scores[0].id, 123456);
        assert_eq!(result.scores[1].id, 654321);
        assert!(result.scores[1].is_official);
    }

    #[test]
    fn score_url_field_is_preserved() {
        let score: Score = serde_json::from_str(SCORE_FIXTURE).expect("failed to deserialize Score");
        assert_eq!(score.url, "https://musescore.com/user/789/scores/123456");
    }
}
