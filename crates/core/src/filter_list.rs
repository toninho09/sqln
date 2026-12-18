//! A list with a filter: the core of the command palette and of the query history.

use crossterm::event::{KeyCode, KeyEvent};

use crate::line_input::{Edit, LineInput};

/// What a key asks from the owner of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListRequest {
    None,
    Cancel,
    /// A row, as a position in `shown`.
    Choose(usize),
}

/// Splits the text of a filter into lowercase words.
pub fn words_of(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

/// Returns true when each word is in one of the texts, in any case. The words are in
/// lowercase, as `words_of` gives them.
pub fn holds_words(texts: &[&str], words: &[String]) -> bool {
    words
        .iter()
        .all(|word| texts.iter().any(|text| contains_lowercase(text, word)))
}

/// Returns true when the lowercase form of `text` holds `word`. An ASCII text needs no
/// copy, so a filter over many names allocates nothing per name.
fn contains_lowercase(text: &str, word: &str) -> bool {
    if !text.is_ascii() {
        return text.to_lowercase().contains(word);
    }
    let word = word.as_bytes();
    word.is_empty()
        || text
            .as_bytes()
            .windows(word.len())
            .any(|window| window.eq_ignore_ascii_case(word))
}

/// The rank of a word that matches a text. A lower rank is a better match.
const RANK_EXACT: u32 = 0;
const RANK_WHOLE_FIRST: u32 = 1;
const RANK_PREFIX: u32 = 2;
const RANK_WHOLE_PART: u32 = 3;
const RANK_PART_START: u32 = 4;
const RANK_CONTAINS: u32 = 5;
const RANK_LETTERS: u32 = 6;
/// The step between two ranks. The position or the span of the match orders the matches
/// of one rank.
const RANK_STEP: u32 = 1000;
/// The letters of a word in order can spread over at most this many characters per letter.
/// A wider spread is noise: almost any long text holds the letters of a short word.
const LETTER_SPREAD: usize = 2;

/// Returns the score of a text for the words of a filter, or `None` when a word does not
/// match. A lower score is a better match. The text and the words are in lowercase.
///
/// Per word, the best match counts: the whole text, the whole first part of the text, then a prefix, then a
/// whole part, then the start of a part, then any place, then the letters of the word in
/// order (as `usrem` in `user_email`). A part starts after a character that is not a letter
/// or a digit. Only a filter of one word matches letters in order: a user who types more
/// words types whole words, and letters in order of each word match almost any long text.
pub fn score(text: &str, words: &[String]) -> Option<u32> {
    let letters = words.len() == 1;
    words.iter().try_fold(0u32, |total, word| {
        word_score(text, word, letters).map(|score| total.saturating_add(score))
    })
}

fn word_score(text: &str, word: &str, letters: bool) -> Option<u32> {
    if word.is_empty() {
        return Some(0);
    }
    let separator = |at: Option<char>| at.is_none_or(|c| !c.is_alphanumeric());
    let found = text.match_indices(word).map(|(at, _)| {
        let starts = separator(text[..at].chars().next_back());
        let ends = separator(text[at + word.len()..].chars().next());
        let rank = match (at == 0, starts, ends) {
            _ if word.len() == text.len() => RANK_EXACT,
            (true, _, true) => RANK_WHOLE_FIRST,
            (true, _, false) => RANK_PREFIX,
            (false, true, true) => RANK_WHOLE_PART,
            (false, true, false) => RANK_PART_START,
            _ => RANK_CONTAINS,
        };
        rank * RANK_STEP + (at as u32).min(RANK_STEP - 1)
    });
    found.min().or_else(|| {
        letters
            .then(|| letters_span(text, word))
            .flatten()
            .map(|span| RANK_LETTERS * RANK_STEP + span)
    })
}

/// Returns the shortest span, in characters, that holds the letters of `word` in order.
fn letters_span(text: &str, word: &str) -> Option<u32> {
    let word: Vec<char> = word.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let widest = word.len() * LETTER_SPREAD;
    let span = (0..text.len())
        .filter(|start| text[*start] == word[0])
        .filter_map(|start| {
            let mut next = 1;
            let mut end = start;
            for (at, c) in text[start + 1..].iter().enumerate().take(widest) {
                if next == word.len() {
                    break;
                }
                if *c == word[next] {
                    next += 1;
                    end = start + 1 + at;
                }
            }
            (next == word.len()).then_some(end - start + 1)
        })
        .filter(|span| *span <= widest)
        .min()?;
    Some((span as u32).min(RANK_STEP - 1))
}

#[derive(Clone, Debug)]
pub struct FilterList<T> {
    items: Vec<T>,
    /// The text of each item for the filter, in lowercase.
    texts: Vec<String>,
    input: LineInput,
    /// The positions in `items` that the filter keeps.
    shown: Vec<usize>,
    /// The score of each row of `shown`, when the list orders its rows by the match.
    scores: Option<Vec<u32>>,
    cursor: usize,
}

impl<T> FilterList<T> {
    pub fn new(items: Vec<T>, text_of: impl Fn(&T) -> String) -> Self {
        let texts = items.iter().map(|item| text_of(item).to_lowercase());
        let texts = texts.collect();
        let shown = (0..items.len()).collect();
        Self {
            items,
            texts,
            input: LineInput::default(),
            shown,
            scores: None,
            cursor: 0,
        }
    }

    /// Returns a list that also finds the letters of a word in order, and that shows the
    /// best matches first. Rows with the same score keep their order.
    pub fn ranked(items: Vec<T>, text_of: impl Fn(&T) -> String) -> Self {
        let scores = Some(vec![0; items.len()]);
        Self {
            scores,
            ..Self::new(items, text_of)
        }
    }

    pub fn input(&self) -> &LineInput {
        &self.input
    }

    /// Moves the cursor of the filter to the character `chars`, as a click on it.
    pub fn set_input_cursor(&mut self, chars: usize) {
        self.input.set_cursor(chars);
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Lists all items, also the items that the filter hides.
    pub fn items(&self) -> &[T] {
        &self.items
    }

    /// Lists the items that the filter keeps.
    pub fn shown(&self) -> impl ExactSizeIterator<Item = &T> {
        self.shown.iter().map(|index| &self.items[*index])
    }

    /// Returns a row, as a position in `shown`.
    pub fn row(&self, index: usize) -> Option<&T> {
        self.shown.get(index).map(|index| &self.items[*index])
    }

    /// Adds items that arrive after the list opened. The filter stays, and the cursor stays
    /// on its row.
    ///
    /// Only the new items pass through the filter, so a list that grows by slices, as a
    /// search that reads files, pays for each slice once. In a plain list the new rows
    /// follow the rows on screen; a ranked list puts each one after the rows with a better
    /// or the same score.
    pub fn extend(&mut self, items: Vec<T>, text_of: impl Fn(&T) -> String) {
        let chosen = self.shown.get(self.cursor).copied();
        let first = self.items.len();
        self.texts
            .extend(items.iter().map(|item| text_of(item).to_lowercase()));
        self.items.extend(items);
        let words = words_of(self.input.text());
        let added = self.matches(first, &words);
        match &mut self.scores {
            None => self.shown.extend(added.into_iter().map(|(index, _)| index)),
            Some(scores) => {
                let old = self.shown.iter().copied().zip(scores.iter().copied());
                let mut merged = Vec::with_capacity(self.shown.len() + added.len());
                let mut old = old.peekable();
                let mut added = added.into_iter().peekable();
                while let Some(next) = match (old.peek(), added.peek()) {
                    (Some(a), Some(b)) if b.1 < a.1 => added.next(),
                    (Some(_), _) => old.next(),
                    (None, _) => added.next(),
                } {
                    merged.push(next);
                }
                (self.shown, *scores) = merged.into_iter().unzip();
            }
        }
        let place = chosen.and_then(|chosen| self.shown.iter().position(|row| *row == chosen));
        self.cursor = place.unwrap_or(0);
    }

    /// Returns the items from `first` that match the words, with their score. A ranked list
    /// sorts them by the score.
    fn matches(&self, first: usize, words: &[String]) -> Vec<(usize, u32)> {
        let texts = &self.texts;
        let range = first..self.items.len();
        if self.scores.is_none() {
            return range
                .filter(|index| holds_words(&[&texts[*index]], words))
                .map(|index| (index, 0))
                .collect();
        }
        let mut found: Vec<(usize, u32)> = range
            .filter_map(|index| score(&texts[index], words).map(|score| (index, score)))
            .collect();
        found.sort_by_key(|(_, score)| *score);
        found
    }

    /// Keeps the items that match each word of the filter.
    fn refilter(&mut self) {
        let words = words_of(self.input.text());
        let found = self.matches(0, &words);
        let (shown, scores) = found.into_iter().unzip();
        self.shown = shown;
        if let Some(old) = &mut self.scores {
            *old = scores;
        }
        self.cursor = 0;
    }

    pub fn paste(&mut self, text: &str) {
        self.input.insert(text.lines().next().unwrap_or(""));
        self.refilter();
    }

    pub fn move_by(&mut self, rows: isize) {
        let last = self.shown.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(rows).min(last);
    }

    pub fn on_key(&mut self, key: KeyEvent) -> ListRequest {
        match key.code {
            KeyCode::Esc => ListRequest::Cancel,
            KeyCode::Enter => ListRequest::Choose(self.cursor),
            KeyCode::Up => {
                self.move_by(-1);
                ListRequest::None
            }
            KeyCode::Down => {
                self.move_by(1);
                ListRequest::None
            }
            _ => {
                if !matches!(self.input.on_key(key), Edit::None | Edit::Moved) {
                    self.refilter();
                }
                ListRequest::None
            }
        }
    }
}
