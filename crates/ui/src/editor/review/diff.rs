//! The changes between two texts: line hunks, with word marks on the paired lines.

use std::time::{Duration, Instant};

/// Paired lines that are longer get no word marks.
const WORD_LIMIT: usize = 16384;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HunkState {
    Pending,
    Accepted,
    Rejected,
}

/// One change: a run of current lines that a run of new lines replaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    /// The first changed line of the current text.
    pub line: usize,
    /// The count of current lines that the change removes.
    pub old: usize,
    pub new: Vec<String>,
    /// The changed character ranges of each removed line, for the lines with a pair.
    pub old_marks: Vec<Vec<(usize, usize)>>,
    /// The changed character ranges of each added line, for the lines with a pair.
    pub new_marks: Vec<Vec<(usize, usize)>>,
    pub state: HunkState,
}

impl Hunk {
    /// Returns the bytes that the hunk keeps.
    pub fn bytes(&self) -> usize {
        let marks = |marks: &Vec<Vec<(usize, usize)>>| {
            marks.iter().map(|m| m.len() * 16 + 24).sum::<usize>()
        };
        self.new
            .iter()
            .map(|line| line.capacity() + 24)
            .sum::<usize>()
            + marks(&self.old_marks)
            + marks(&self.new_marks)
            + 96
    }
}

/// Returns the changes between two texts. `first_line` moves them to their place in
/// the editor, when the texts are a part of it.
pub fn diff_hunks(before: &str, after: &str, first_line: usize, timeout: Duration) -> Vec<Hunk> {
    // An empty text has no line to remove, so its change only adds lines.
    let old: Vec<&str> = if before.is_empty() {
        Vec::new()
    } else {
        before.split('\n').collect()
    };
    let new: Vec<&str> = after.split('\n').collect();
    let deadline = Instant::now() + timeout;
    let ops = similar::capture_diff_slices_deadline(
        similar::Algorithm::Myers,
        &old,
        &new,
        Some(deadline),
    );
    let mut ranges: Vec<(std::ops::Range<usize>, std::ops::Range<usize>)> = Vec::new();
    for op in ops {
        let (tag, a, b) = op.as_tag_tuple();
        if tag == similar::DiffTag::Equal {
            continue;
        }
        match ranges.last_mut() {
            Some((last_a, last_b)) if last_a.end == a.start && last_b.end == b.start => {
                last_a.end = a.end;
                last_b.end = b.end;
            }
            _ => ranges.push((a, b)),
        }
    }
    ranges
        .into_iter()
        .map(|(a, b)| {
            let pairs = a.len().min(b.len());
            let (old_marks, new_marks) = (0..pairs)
                .map(|i| word_marks(old[a.start + i], new[b.start + i]))
                .unzip();
            Hunk {
                line: first_line + a.start,
                old: a.len(),
                new: new[b].iter().map(|line| (*line).to_owned()).collect(),
                old_marks,
                new_marks,
                state: HunkState::Pending,
            }
        })
        .collect()
}

/// Returns the changed character ranges of two lines, with an exclusive end.
/// Changed character ranges of one line.
type Marks = Vec<(usize, usize)>;

fn word_marks(old: &str, new: &str) -> (Marks, Marks) {
    if old.len() + new.len() >= WORD_LIMIT {
        return (Vec::new(), Vec::new());
    }
    let diff = similar::TextDiff::configure()
        .timeout(Duration::from_millis(30))
        .diff_words(old, new);
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let (mut at_a, mut at_b) = (0, 0);
    let push = |marks: &mut Vec<(usize, usize)>, start: usize, end: usize| match marks.last_mut() {
        Some(last) if last.1 == start => last.1 = end,
        _ => marks.push((start, end)),
    };
    for change in diff.iter_all_changes() {
        let count = change.value().chars().count();
        match change.tag() {
            similar::ChangeTag::Equal => {
                at_a += count;
                at_b += count;
            }
            similar::ChangeTag::Delete => {
                push(&mut a, at_a, at_a + count);
                at_a += count;
            }
            similar::ChangeTag::Insert => {
                push(&mut b, at_b, at_b + count);
                at_b += count;
            }
        }
    }
    (a, b)
}
