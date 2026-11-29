//! The user's word list: technical terms and names the model gets wrong.
//!
//! Each line of `~/.config/walkie/words` is a term, optionally followed by a
//! colon and comma-separated sound-alikes the model writes instead:
//!
//! ```text
//! Herdr: herder
//! SQL: sequel
//! .zshrc: zish rc, zish are see
//! GitHub
//! ```
//!
//! Matching ignores case, punctuation and spacing, so `herdr`, `Git Hub`,
//! `G U I` and `zish-rc` all match. The term is typed exactly as
//! written. A term with no sound-alikes still fixes its own spelling and case.

use std::collections::HashMap;

/// Longest run of transcript words one entry can match. "z s h r c" is 5.
const MAX_RUN: usize = 8;

#[derive(Debug, Default)]
pub struct Words {
    /// Lowercased letters and digits of a spoken form → the term to type.
    by_key: HashMap<String, String>,
}

/// Letters and digits only, lowercased: what two spellings must share to match.
fn key(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl Words {
    /// Parses a word list. Returns the list and a warning per bad line.
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut words = Self::default();
        let mut warnings = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (term, aliases) = line.split_once(':').unwrap_or((line, ""));
            let term = term.trim();
            if key(term).is_empty() {
                warnings.push(format!("line {}: no term before the colon", i + 1));
                continue;
            }
            // "C++" and "C#" reduce to "c", which would turn every lone C
            // into them; such terms match only through their sound-alikes.
            let own = Some(key(term)).filter(|k| k.chars().count() > 1);
            for k in own.into_iter().chain(aliases.split(',').map(key)) {
                if !k.is_empty() {
                    words.by_key.insert(k, term.to_owned());
                }
            }
        }
        (words, warnings)
    }

    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }

    /// Replaces every run of words that matches an entry, longest run first.
    pub fn apply(&self, text: &str) -> String {
        if self.is_empty() {
            return text.to_owned();
        }
        let tokens: Vec<Token> = text.split_whitespace().map(Token::new).collect();
        let mut out: Vec<String> = Vec::with_capacity(tokens.len());
        let mut i = 0;
        while i < tokens.len() {
            let longest = MAX_RUN.min(tokens.len() - i);
            let hit = (1..=longest).rev().find_map(|n| {
                let run = &tokens[i..i + n];
                // Punctuation inside a run ("zish, rc.") would be lost; a
                // sentence break between two words means they aren't one term.
                // A bare "-" would be swallowed into the match.
                if run[..n - 1].iter().any(Token::breaks_sentence) || run.iter().any(|t| t.key.is_empty()) {
                    return None;
                }
                let k: String = run.iter().map(|t| t.key.as_str()).collect();
                self.by_key.get(&k).map(|term| (n, term))
            });
            if let Some((n, term)) = hit {
                let (first, last) = (&tokens[i], &tokens[i + n - 1]);
                let (lead, trail) = trim_overlap(first.lead, term, last.trail);
                out.push(format!("{lead}{term}{}{trail}", last.possessive));
                i += n;
            } else {
                out.push(tokens[i].raw.to_owned());
                i += 1;
            }
        }
        out.join(" ")
    }
}

/// A transcript word split into punctuation and the part that gets matched.
struct Token<'a> {
    raw: &'a str,
    /// Punctuation before the word, like an opening quote.
    lead: &'a str,
    key: String,
    /// `'s` on the end, kept after the replacement.
    possessive: &'a str,
    /// Punctuation after the word.
    trail: &'a str,
}

impl<'a> Token<'a> {
    fn new(raw: &'a str) -> Self {
        let start = raw.find(char::is_alphanumeric).unwrap_or(raw.len());
        let end = raw[start..]
            .char_indices()
            .rfind(|(_, c)| c.is_alphanumeric())
            .map_or(start, |(i, c)| start + i + c.len_utf8());
        let (lead, core, trail) = (&raw[..start], &raw[start..end], &raw[end..]);
        let (core, possessive) = ["'s", "\u{2019}s", "'S"]
            .iter()
            .find_map(|p| core.strip_suffix(p).filter(|c| !c.is_empty()).map(|c| (c, &raw[start + c.len()..end])))
            .unwrap_or((core, ""));
        Self { raw, lead, key: key(core), possessive, trail }
    }

    fn breaks_sentence(&self) -> bool {
        self.trail.contains(['.', '?', '!', ',', ';', ':'])
    }
}

/// Drops punctuation around the match that `term` already has, so a
/// transcript ".zshrc" doesn't become "..zshrc" or "C++" "C++++".
fn trim_overlap<'a, 'b>(lead: &'a str, term: &str, trail: &'b str) -> (&'a str, &'b str) {
    let term_lead = &term[..term.find(char::is_alphanumeric).unwrap_or(term.len())];
    let term_end = term.char_indices().rev().find(|(_, c)| c.is_alphanumeric()).map_or(0, |(i, c)| i + c.len_utf8());
    let term_trail = &term[term_end..];
    (lead.strip_suffix(term_lead).unwrap_or(lead), trail.strip_prefix(term_trail).unwrap_or(trail))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix(list: &str, text: &str) -> String {
        let (words, warnings) = Words::parse(list);
        assert!(warnings.is_empty(), "{warnings:?}");
        words.apply(text)
    }

    const LIST: &str = "
        # my words
        Herdr: herder
        SQL: sequel
        GUI: gooey
        .zshrc: zish rc, zish are see
        GitHub
        niri
    ";

    #[test]
    fn sound_alikes_become_the_term() {
        assert_eq!(fix(LIST, "Run it in herder."), "Run it in Herdr.");
        assert_eq!(fix(LIST, "Write a sequel query and open the gooey."), "Write a SQL query and open the GUI.");
        assert_eq!(fix(LIST, "Edit my zish RC file"), "Edit my .zshrc file");
    }

    #[test]
    fn case_spacing_and_hyphens_dont_matter() {
        assert_eq!(fix(LIST, "Herder is open"), "Herdr is open");
        assert_eq!(fix(LIST, "Push it to Git Hub."), "Push it to GitHub.");
        assert_eq!(fix(LIST, "my Zish-rc"), "my .zshrc");
        assert_eq!(fix(LIST, "Niri is a compositor"), "niri is a compositor");
    }

    #[test]
    fn spelled_letters_match() {
        assert_eq!(fix(LIST, "open the G U I"), "open the GUI");
        assert_eq!(fix(LIST, "open the G-U-I now"), "open the GUI now");
    }

    #[test]
    fn punctuation_around_the_match_stays() {
        assert_eq!(fix(LIST, "\"herder\", she said"), "\"Herdr\", she said");
        assert_eq!(fix(LIST, "herder's config"), "Herdr's config");
        assert_eq!(fix(LIST, "the .zshrc file"), "the .zshrc file");
        assert_eq!(fix(LIST, "is it sequel?"), "is it SQL?");
        assert_eq!(fix(LIST, "herder - the app"), "Herdr - the app");
        assert_eq!(fix("C++: c plus plus", "I write C++ and c plus plus."), "I write C++ and C++.");
        assert_eq!(fix("C++: c plus plus", "a C program"), "a C program");
    }

    #[test]
    fn sentence_breaks_split_runs() {
        assert_eq!(fix("ab: a b", "Plan a. B is next"), "Plan a. B is next");
        assert_eq!(fix("ab: a b", "plan a b next"), "plan ab next");
    }

    #[test]
    fn other_words_are_untouched() {
        let s = "Ask not what your  country can do for you.";
        assert_eq!(fix(LIST, s), "Ask not what your country can do for you.");
        assert_eq!(Words::default().apply(s), s);
    }

    #[test]
    fn bad_lines_warn() {
        let (words, warnings) = Words::parse(": herder\nSQL: sequel");
        assert_eq!(warnings, ["line 1: no term before the colon"]);
        assert_eq!(words.apply("sequel"), "SQL");
    }
}
