//! Keyword search over guide snapshots. The device's own search is not used.

use nasne_sdk::Program;
use unicode_normalization::UnicodeNormalization;

const MAX_QUERY_BYTES: usize = 512;
const MAX_KEYWORDS: usize = 16;

/// Validated search conditions. Every keyword must match.
pub(super) struct Search {
    keywords: Vec<String>,
    service_id: Option<u32>,
    start: i64,
    end: i64,
}

impl Search {
    pub fn new(
        query: &str,
        service_id: Option<u32>,
        start: Option<i64>,
        end: Option<i64>,
    ) -> Result<Self, &'static str> {
        let keywords: Vec<_> = if query.len() > MAX_QUERY_BYTES {
            Vec::new()
        } else {
            normalize(query)
                .split_whitespace()
                .map(Into::into)
                .collect()
        };
        if keywords.is_empty() || keywords.len() > MAX_KEYWORDS {
            return Err("query must contain 1-16 keywords in at most 512 UTF-8 bytes");
        }
        if service_id.is_some_and(|id| id > u32::from(u16::MAX)) {
            return Err("service_id must be a 16-bit value");
        }
        if [start, end]
            .into_iter()
            .flatten()
            .any(|time| !(0..=253402300799).contains(&time))
            || matches!((start, end), (Some(start), Some(end)) if end <= start)
        {
            return Err("end_time must be after start_time and both must be valid");
        }
        Ok(Self {
            keywords,
            service_id,
            start: start.unwrap_or(i64::MIN),
            end: end.unwrap_or(i64::MAX),
        })
    }

    pub fn matches(&self, program: &Program) -> bool {
        if self
            .service_id
            .is_some_and(|id| program.service_id != Some(id))
            || !overlaps(program, self.start, self.end)
        {
            return false;
        }
        let text = [&program.title, &program.description]
            .map(|text| normalize(text.as_deref().unwrap_or_default()));
        self.keywords
            .iter()
            .all(|keyword| text.iter().any(|text| text.contains(keyword)))
    }
}

/// Whether a program overlaps a half-open interval. Programs without a start
/// time are kept, because they cannot be ruled out.
pub(super) fn overlaps(program: &Program, start: i64, end: i64) -> bool {
    program.start_time.is_none_or(|time| {
        time < end
            && time.saturating_add(i64::from(program.duration_seconds.unwrap_or(0)).max(1)) > start
    })
}

/// Makes full-width/half-width and upper/lower case forms equal. Squared program
/// marks become bracketed text, as Web shows them. Hiragana, katakana and kanji
/// variants stay distinct.
fn normalize(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for char in text.chars() {
        match char {
            '\u{1f130}'..='\u{1f14f}' | '\u{1f200}'..='\u{1f2ff}' | '㊙' => {
                plain.extend(['[', char, ']']);
            }
            // Variation selectors only choose how a mark is drawn.
            '\u{fe0e}' | '\u{fe0f}' => {}
            // NFKC maps the full-width forms of these but not the originals.
            '\u{301c}' => plain.push('~'),
            '\u{2212}' => plain.push('-'),
            _ => plain.push(char),
        }
    }
    plain.nfkc().flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(title: &str, description: &str) -> Program {
        Program {
            title: Some(title.into()),
            description: Some(description.into()),
            start_time: Some(1000),
            duration_seconds: Some(100),
            service_id: Some(101),
            ..Default::default()
        }
    }

    fn found(query: &str, title: &str, description: &str) -> bool {
        Search::new(query, None, None, None)
            .unwrap()
            .matches(&program(title, description))
    }

    #[test]
    fn width_and_case_variants_match_in_both_directions() {
        for (one, other) in [
            ("ニュース", "ﾆｭｰｽ"),
            ("ドラマ・パン", "ﾄﾞﾗﾏ･ﾊﾟﾝ"),
            ("ＮＨＫスペシャル２０２６", "nhkスペシャル2026"),
            ("ガ", "カ\u{3099}"),
            ("Ａ〜Ｂ", "a～b"),
            ("−１", "-1"),
            ("🈟ドラマ", "[新]ドラマ"),
            ("🈞\u{fe0f}映画", "［再］映画"),
            ("ΣΑΣ", "σας".replace('ς', "σ").as_str()),
        ] {
            assert!(found(one, &format!("前{other}後"), ""), "{one} in {other}");
            assert!(found(other, "", &format!("前{one}後")), "{other} in {one}");
        }
        assert!(!found("にゅーす", "ニュース", ""));
        assert!(!found("ハン", "パン", ""));
    }

    #[test]
    fn every_keyword_must_match_the_title_or_description() {
        assert!(found("東京　天気", "天気予報", "東京の空"));
        assert!(!found("東京 大阪", "天気予報", "東京の空"));
        // A keyword never matches across the two fields.
        assert!(!found("予報東京", "天気予報", "東京の空"));
        let search = Search::new("天気", None, None, None).unwrap();
        assert!(!search.matches(&Program::default()));
    }

    #[test]
    fn filters_by_channel_and_overlapping_half_open_interval() {
        let matches = |service, start, end| {
            Search::new("a", service, start, end)
                .unwrap()
                .matches(&program("a", ""))
        };
        assert!(matches(Some(101), None, None));
        assert!(!matches(Some(102), None, None));
        assert!(matches(None, Some(1099), None));
        assert!(!matches(None, Some(1100), None));
        assert!(matches(None, None, Some(1001)));
        assert!(!matches(None, None, Some(1000)));
        let unknown = Program {
            start_time: None,
            ..program("a", "")
        };
        let search = Search::new("a", None, Some(1), Some(2)).unwrap();
        assert!(search.matches(&unknown));
    }

    #[test]
    fn rejects_unusable_conditions() {
        let long = "あ".repeat(171);
        let many = "a ".repeat(17);
        for query in ["", " \u{3000}\t", &long, &many] {
            assert!(Search::new(query, None, None, None).is_err(), "{query}");
        }
        assert!(Search::new(&long[..510], None, None, None).is_ok());
        assert!(Search::new(&many[..32], None, None, None).is_ok());
        assert!(Search::new("a", Some(65536), None, None).is_err());
        for (start, end) in [
            (Some(-1), None),
            (None, Some(253402300800)),
            (Some(10), Some(10)),
            (Some(11), Some(10)),
        ] {
            assert!(Search::new("a", None, start, end).is_err());
        }
    }
}
