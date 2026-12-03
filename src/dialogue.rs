//! Speech boxes: what a villager says (or what the hero sees when looking at something) types out a
//! letter at a time in a box over the map, a page at a time. The hero never speaks.

use iced::time::{Duration, Instant};

/// How fast the words type out.
const LETTERS_PER_SECOND: f32 = 45.0;
/// The most letters on one page of the box: about three lines.
const PAGE_LETTERS: usize = 150;

pub struct Dialogue {
    /// Who's talking, or `None` when the hero is just looking at something.
    pub speaker: Option<&'static str>,
    pages: Vec<String>,
    page: usize,
    /// When the current page started typing out.
    started: Instant,
}

impl Dialogue {
    pub fn new(speaker: Option<&'static str>, text: &str, now: Instant) -> Self {
        Dialogue { speaker, pages: paginate(text, PAGE_LETTERS), page: 0, started: now }
    }

    /// The part of the current page typed out so far.
    pub fn shown(&self, now: Instant) -> &str {
        let page = &self.pages[self.page];
        let letters = (now.saturating_duration_since(self.started).as_secs_f32() * LETTERS_PER_SECOND) as usize;
        match page.char_indices().nth(letters) {
            Some((end, _)) => &page[..end],
            None => page,
        }
    }

    /// Whether the current page has finished typing out.
    pub fn typed(&self, now: Instant) -> bool {
        self.shown(now).len() == self.pages[self.page].len()
    }

    /// Whether there's another page after this one.
    pub fn more(&self) -> bool {
        self.page + 1 < self.pages.len()
    }

    /// The action button: finishes typing the page if it's still going, otherwise turns to the next page.
    /// Returns false once the last page has been read, when the box should close.
    pub fn advance(&mut self, now: Instant) -> bool {
        if !self.typed(now) {
            // Pretend the page started long enough ago to be fully typed.
            self.started = now - Duration::from_secs(3600);
            true
        } else if self.more() {
            self.page += 1;
            self.started = now;
            true
        } else {
            false
        }
    }
}

/// Splits `text` into pages of at most `limit` letters, keeping whole sentences together where they
/// fit and otherwise breaking between words.
fn paginate(text: &str, limit: usize) -> Vec<String> {
    let mut pages = Vec::new();
    let mut page = String::new();
    for sentence in sentences(text) {
        let fits = |page: &str, more: &str| page.is_empty() || page.chars().count() + 1 + more.chars().count() <= limit;
        if !fits(&page, sentence) {
            pages.push(std::mem::take(&mut page));
        }
        if sentence.chars().count() <= limit {
            if !page.is_empty() {
                page.push(' ');
            }
            page.push_str(sentence);
            continue;
        }
        // A sentence too long for a page of its own: break it between words.
        for word in sentence.split_whitespace() {
            if !fits(&page, word) {
                pages.push(std::mem::take(&mut page));
            }
            if !page.is_empty() {
                page.push(' ');
            }
            page.push_str(word);
        }
    }
    if !page.is_empty() || pages.is_empty() {
        pages.push(page);
    }
    pages
}

/// The sentences of `text`, each keeping its closing punctuation (and any closing quote).
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (i, &(at, c)) in chars.iter().enumerate() {
        let next = chars.get(i + 1).map(|&(_, c)| c);
        if matches!(c, '.' | '!' | '?') && next.is_none_or(char::is_whitespace) {
            let end = at + c.len_utf8();
            out.push(text[start..end].trim());
            start = end;
        }
    }
    if !text[start..].trim().is_empty() {
        out.push(text[start..].trim());
    }
    out.retain(|s| !s.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_lines_fit_on_one_page() {
        assert_eq!(paginate("Hello there. How are you?", 150), vec!["Hello there. How are you?"]);
    }

    #[test]
    fn long_speeches_break_between_sentences() {
        let text =
            "The wolves used to be beasts like us, you know. Then the Hush came. They stopped speaking, and then they stopped remembering.";
        let pages = paginate(text, 70);
        assert_eq!(
            pages,
            vec![
                "The wolves used to be beasts like us, you know. Then the Hush came.",
                "They stopped speaking, and then they stopped remembering."
            ]
        );
    }

    #[test]
    fn a_sentence_longer_than_a_page_breaks_between_words() {
        let text = "one two three four five six seven eight nine ten";
        let pages = paginate(text, 15);
        assert!(pages.iter().all(|page| page.len() <= 15), "{pages:?}");
        assert_eq!(pages.join(" "), text);
    }

    #[test]
    fn the_button_finishes_typing_then_turns_pages_then_closes() {
        let now = Instant::now();
        let mut talk = Dialogue::new(Some("Pip"), &"Word. ".repeat(40), now);
        assert!(talk.more());
        assert_eq!(talk.shown(now), "");
        assert!(talk.advance(now));
        assert!(talk.typed(now));
        while talk.more() {
            assert!(talk.advance(now));
            assert!(!talk.typed(now));
            assert!(talk.advance(now));
        }
        assert!(!talk.advance(now));
    }
}
