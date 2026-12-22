//! Local editorial hints. The score is a count of passed checks, never a
//! prediction of how a search engine will rank a page.
#[derive(Default)]
pub struct Article<'a> {
    pub title: &'a str,
    pub slug: &'a str,
    pub description: &'a str,
    pub body: &'a str,
    pub headings: &'a str,
    pub focus: &'a str,
    pub synonyms: &'a str,
    pub related: &'a str,
    pub cornerstone: bool,
    pub missing_alt: usize,
    pub internal: bool,
    pub external: bool,
}

pub struct Review {
    pub checks: Vec<(&'static str, bool)>,
    pub words: usize,
    pub mentions: usize,
    pub ease: Option<i32>,
}

// RustFS links stay on the panel origin even when the public site runs elsewhere.
pub fn preview_image(src: &str) -> Option<&str> {
    let src = src.trim();
    ((src.starts_with("/media/") || src.starts_with("https://")) && crate::inline::safe_link(src))
        .then_some(src)
}

fn normalized(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\u{200c}')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn phrases(list: &str) -> impl Iterator<Item = String> + '_ {
    list.split([',', '،', '\n'])
        .map(normalized)
        .filter(|s| !s.is_empty())
        .take(10)
}

fn syllables(word: &str) -> usize {
    let mut vowel = false;
    let mut groups = 0usize;
    for c in word.to_lowercase().chars() {
        let next = "aeiouy".contains(c);
        if next && !vowel {
            groups += 1
        }
        vowel = next;
    }
    groups
        .saturating_sub(usize::from(word.ends_with('e')))
        .max(1)
}

impl Article<'_> {
    pub fn review(&self) -> Review {
        let text = normalized(self.body);
        let words = text.split_whitespace().count();
        let sentences = self
            .body
            .split(['.', '!', '?', '؟', '。', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        let count = sentences.len().max(1);
        let focus = normalized(self.focus);
        let mut keys = vec![focus.clone()];
        keys.extend(phrases(self.synonyms));
        keys.retain(|s| !s.is_empty());
        let mentions = keys.iter().map(|k| text.matches(k).count()).sum::<usize>();
        let contains = |s: &str| {
            let s = normalized(s);
            keys.iter().any(|key| s.contains(key))
        };
        let long = sentences
            .iter()
            .filter(|s| s.split_whitespace().count() > 20)
            .count();
        let varied = !sentences.windows(3).any(|items| {
            let first = items[0].split_whitespace().next();
            items
                .iter()
                .all(|text| text.split_whitespace().next() == first)
        });
        let mut checks = vec![
            ("Add a focus keyphrase", !focus.is_empty()),
            ("Use the keyphrase in the title", contains(self.title)),
            ("Use the keyphrase in the slug", contains(self.slug)),
            (
                "Introduce the keyphrase early",
                contains(self.body.lines().next().unwrap_or_default()),
            ),
            (
                "Use the keyphrase in the description",
                contains(self.description),
            ),
            ("Use the keyphrase in a heading", contains(self.headings)),
            (
                "Avoid keyword stuffing",
                mentions > 0 && (words < 50 || mentions * 100 <= words * 3),
            ),
            (
                "Cover related keyphrases",
                phrases(self.related).all(|key| text.contains(&key)),
            ),
            (
                "Keep the title between 30 and 60 characters",
                (30..=60).contains(&self.title.chars().count()),
            ),
            (
                "Write a description of 120 to 160 characters",
                (120..=160).contains(&self.description.chars().count()),
            ),
            (
                "Add enough detail",
                words >= if self.cornerstone { 900 } else { 300 },
            ),
            (
                "Add internal links",
                self.internal || self.body.contains("](/"),
            ),
            (
                "Cite external sources",
                self.external || self.body.contains("](http"),
            ),
            (
                "Describe images with alternative text",
                self.missing_alt == 0,
            ),
            (
                "Break up long paragraphs",
                self.body
                    .split("\n\n")
                    .all(|p| p.split_whitespace().count() < 150),
            ),
            (
                "Use headings for long sections",
                words < 300 || self.headings.lines().count() * 300 >= words,
            ),
            ("Keep sentences concise", long * 4 <= count),
            ("Vary sentence openings", varied),
        ];
        let ease = if words > 0 && text.is_ascii() {
            let syllables = text.split_whitespace().map(syllables).sum::<usize>();
            let score = 206.835
                - 1.015 * words as f64 / count as f64
                - 84.6 * syllables as f64 / words as f64;
            let passive = sentences
                .iter()
                .filter(|sentence| {
                    let mut auxiliary = false;
                    for word in sentence.split_whitespace() {
                        if auxiliary && word.ends_with("ed") {
                            return true;
                        }
                        auxiliary = matches!(word, "is" | "was" | "are" | "were" | "been" | "be");
                    }
                    false
                })
                .count();
            let transitions = sentences
                .iter()
                .filter(|sentence| {
                    sentence.to_lowercase().split_whitespace().any(|word| {
                        matches!(
                            word.trim_end_matches(','),
                            "also"
                                | "finally"
                                | "because"
                                | "however"
                                | "then"
                                | "therefore"
                                | "first"
                                | "next"
                                | "but"
                        )
                    })
                })
                .count();
            checks.extend([
                ("Prefer active sentences", passive * 10 <= count),
                (
                    "Connect ideas with transitions",
                    transitions * 10 >= count * 3,
                ),
                ("Keep English easy to read", score >= 60.0),
                (
                    "Review potentially exclusionary wording",
                    !["mankind", "chairman", "manpower", "policeman"]
                        .iter()
                        .any(|w| text.split_whitespace().any(|s| s == *w)),
                ),
            ]);
            Some(score.round() as i32)
        } else {
            None
        };
        Review {
            checks,
            words,
            mentions,
            ease,
        }
    }
}

#[test]
fn persian_keyphrases_skip_english_only_checks() {
    let review = Article {
        focus: "رودخانه",
        synonyms: "رود، جویبار",
        body: "کنار جویبار",
        ..Default::default()
    }
    .review();
    assert_eq!(review.mentions, 1);
    assert_eq!(review.words, 2);
    assert!(review.ease.is_none());
}
