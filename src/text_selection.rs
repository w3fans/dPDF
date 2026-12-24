//! Select page text the way it reads: along lines, by character or by word.
use crate::document::NormalizedRect;

#[derive(Clone, Copy, Debug)]
pub struct TextChar {
    pub value: char,
    /// Characters PDFium adds for spacing can have no area of their own.
    pub bounds: Option<NormalizedRect>,
}

#[derive(Debug)]
struct Line {
    chars: std::ops::Range<usize>,
    bounds: NormalizedRect,
}

/// One page's characters in reading order. Points and highlights use the page as
/// rendered before view rotation; lines are kept upright internally.
#[derive(Debug, Default)]
pub struct PageText {
    chars: Vec<TextChar>,
    lines: Vec<Line>,
    /// Clockwise quarter turns that make most of the text read left to right.
    turns: u8,
}

fn union(a: NormalizedRect, b: NormalizedRect) -> NormalizedRect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    NormalizedRect {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}

/// How far a coordinate lies outside a span, or zero inside it.
fn distance(value: f32, start: f32, length: f32) -> f32 {
    (start - value).max(value - start - length).max(0.0)
}

fn center(bounds: NormalizedRect) -> (f32, f32) {
    (
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    )
}

/// Find which way most characters follow each other.
fn reading_turns(chars: &[TextChar]) -> u8 {
    let mut votes = [0usize; 4];
    for pair in chars.windows(2) {
        if let (Some(a), Some(b)) = (pair[0].bounds, pair[1].bounds) {
            let ((ax, ay), (bx, by)) = (center(a), center(b));
            let (x, y) = (bx - ax, by - ay);
            let turns = match (x.abs() >= y.abs(), x >= 0.0, y >= 0.0) {
                (true, true, _) => 0,
                (true, false, _) => 2,
                (false, _, true) => 3,
                (false, _, false) => 1,
            };
            votes[turns] += 1;
        }
    }
    // Prefer upright text when the count is tied.
    (0..4).rev().max_by_key(|&turns| votes[turns]).unwrap_or(0) as u8
}

fn is_word(value: char) -> bool {
    value.is_alphanumeric() || value == '_'
}

impl PageText {
    pub fn new(mut chars: Vec<TextChar>) -> Self {
        let turns = reading_turns(&chars);
        for char in &mut chars {
            char.bounds = char.bounds.map(|bounds| bounds.rotated(turns));
        }
        let mut lines: Vec<Line> = Vec::new();
        let mut open = false;
        for (index, char) in chars.iter().enumerate() {
            if matches!(char.value, '\r' | '\n') {
                open = false;
                continue;
            }
            let Some(bounds) = char.bounds else {
                continue;
            };
            if open && let Some(line) = lines.last_mut() {
                // Another row, or a jump back to the left, starts a new line even
                // when the PDF has no line break there.
                let overlap = (line.bounds.y + line.bounds.height).min(bounds.y + bounds.height)
                    - line.bounds.y.max(bounds.y);
                let row = overlap > line.bounds.height.min(bounds.height) * 0.3;
                if row && bounds.x + bounds.width >= line.bounds.x {
                    line.chars.end = index + 1;
                    line.bounds = union(line.bounds, bounds);
                    continue;
                }
            }
            lines.push(Line {
                chars: index..index + 1,
                bounds,
            });
            open = true;
        }
        // PDFium lists some rotated pages from the last line to the first.
        let rising = lines
            .windows(2)
            .filter(|pair| center(pair[1].bounds).1 < center(pair[0].bounds).1)
            .count();
        if rising * 2 > lines.len() {
            let mut ordered = Vec::with_capacity(chars.len());
            lines.reverse();
            for line in &mut lines {
                if !ordered.is_empty() {
                    ordered.extend(['\r', '\n'].map(|value| TextChar {
                        value,
                        bounds: None,
                    }));
                }
                let start = ordered.len();
                ordered.extend_from_slice(&chars[line.chars.clone()]);
                line.chars = start..ordered.len();
            }
            chars = ordered;
        }
        Self {
            chars,
            lines,
            turns,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    fn upright(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let point = NormalizedRect {
            x,
            y,
            width: 0.0,
            height: 0.0,
        }
        .rotated(self.turns);
        (point.x, point.y)
    }

    fn line_at(&self, (x, y): (f32, f32)) -> Option<&Line> {
        // Rows matter more than columns: dragging past the end of a line should
        // stay on it instead of jumping to a closer line above or below. Tall
        // line boxes can overlap, so the nearer middle decides between those.
        let score = |line: &Line| {
            distance(y, line.bounds.y, line.bounds.height) * 4.0
                + distance(x, line.bounds.x, line.bounds.width)
                + (y - center(line.bounds).1).abs() * 0.01
        };
        self.lines
            .iter()
            .min_by(|a, b| score(a).total_cmp(&score(b)))
    }

    /// The boundary between two characters closest to a point.
    fn caret(&self, point: (f32, f32)) -> Option<usize> {
        let point = self.upright(point);
        let line = self.line_at(point)?;
        let mut caret = line.chars.start;
        for index in line.chars.clone() {
            if let Some(bounds) = self.chars[index].bounds
                && bounds.x + bounds.width / 2.0 < point.0
            {
                caret = index + 1;
            }
        }
        Some(caret)
    }

    /// Characters between two points, in either drag direction.
    pub fn between(&self, start: (f32, f32), end: (f32, f32)) -> std::ops::Range<usize> {
        match (self.caret(start), self.caret(end)) {
            (Some(a), Some(b)) => a.min(b)..a.max(b),
            _ => 0..0,
        }
    }

    /// The word under a point. Punctuation is selected on its own.
    pub fn word_at(&self, point: (f32, f32)) -> std::ops::Range<usize> {
        let (x, y) = self.upright(point);
        let Some(line) = self.line_at((x, y)) else {
            return 0..0;
        };
        let hit = line.chars.clone().find(|&index| {
            self.chars[index].bounds.is_some_and(|bounds| {
                distance(x, bounds.x, bounds.width) <= 0.0
                    && distance(y, line.bounds.y, line.bounds.height) <= 0.0
            })
        });
        let (Some(hit), line) = (hit, line.chars.clone()) else {
            return 0..0;
        };
        if self.chars[hit].value.is_whitespace() {
            return 0..0;
        }
        if !is_word(self.chars[hit].value) {
            return hit..hit + 1;
        }
        let word = |index: &usize| is_word(self.chars[*index].value);
        let start = (line.start..hit).rev().take_while(word).last();
        let end = (hit..line.end).take_while(word).last();
        start.unwrap_or(hit)..end.unwrap_or(hit) + 1
    }

    pub fn all(&self) -> std::ops::Range<usize> {
        0..self.chars.len()
    }

    pub fn text(&self, range: std::ops::Range<usize>) -> String {
        self.chars[range].iter().map(|char| char.value).collect()
    }

    /// One highlight per selected line, as tall as the line.
    pub fn highlights(&self, range: std::ops::Range<usize>) -> Vec<NormalizedRect> {
        let first = self
            .lines
            .partition_point(|line| line.chars.end <= range.start);
        self.lines[first..]
            .iter()
            .take_while(|line| line.chars.start < range.end)
            .filter_map(|line| {
                let selected = line.chars.start.max(range.start)..line.chars.end.min(range.end);
                let bounds = self.chars[selected]
                    .iter()
                    .filter_map(|char| char.bounds)
                    .reduce(union)?;
                Some(
                    NormalizedRect {
                        y: line.bounds.y,
                        height: line.bounds.height,
                        ..bounds
                    }
                    .rotated((4 - self.turns) % 4),
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Place each character in a 0.01-wide cell.
    fn row(chars: &mut Vec<TextChar>, text: &str, x: f32, y: f32) {
        for (index, value) in text.chars().enumerate() {
            chars.push(TextChar {
                value,
                bounds: Some(NormalizedRect {
                    x: x + index as f32 * 0.01,
                    y,
                    width: 0.01,
                    height: 0.02,
                }),
            });
        }
    }

    fn line_break(chars: &mut Vec<TextChar>) {
        for value in ['\r', '\n'] {
            chars.push(TextChar {
                value,
                bounds: None,
            });
        }
    }

    fn paragraph() -> PageText {
        let mut chars = Vec::new();
        row(&mut chars, "alpha beta gamma", 0.1, 0.1);
        line_break(&mut chars);
        row(&mut chars, "second line", 0.1, 0.15);
        PageText::new(chars)
    }

    #[test]
    fn a_two_line_drag_takes_the_rest_of_the_first_and_the_start_of_the_second_line() {
        let page = paragraph();
        let start = (0.161, 0.11);
        let end = (0.159, 0.16);
        let range = page.between(start, end);
        assert_eq!(page.text(range.clone()), "beta gamma\r\nsecond");
        assert_eq!(page.between(end, start), range);
        let highlights = page.highlights(range);
        assert_eq!(highlights.len(), 2);
        assert!((highlights[0].x - 0.16).abs() < 1e-4 && (highlights[1].x - 0.1).abs() < 1e-4);
        assert!((highlights[1].width - 0.06).abs() < 1e-4);
    }

    #[test]
    fn a_level_drag_selects_and_points_outside_text_snap_to_their_line() {
        let page = paragraph();
        assert_eq!(page.text(page.between((0.1, 0.11), (0.15, 0.11))), "alpha");
        assert_eq!(
            page.text(page.between((0.0, 0.11), (0.9, 0.11))),
            "alpha beta gamma"
        );
        assert_eq!(
            page.text(page.between((0.5, 0.9), (0.0, 0.0))),
            page.text(page.all())
        );
        assert_eq!(page.between((0.12, 0.11), (0.12, 0.11)).len(), 0);
    }

    #[test]
    fn columns_stay_separate_when_text_runs_down_one_before_the_other() {
        let mut chars = Vec::new();
        for (text, x, y) in [
            ("left one", 0.1, 0.1),
            ("left two", 0.1, 0.15),
            ("right one", 0.6, 0.1),
            ("right two", 0.6, 0.15),
        ] {
            // No line breaks: some PDFs only move the pen.
            row(&mut chars, text, x, y);
        }
        let page = PageText::new(chars);
        assert_eq!(page.lines.len(), 4);
        assert_eq!(
            page.text(page.between((0.1, 0.11), (0.18, 0.16))),
            "left oneleft two"
        );
        assert_eq!(
            page.text(page.between((0.6, 0.11), (0.69, 0.11))),
            "right one"
        );
    }

    #[test]
    fn sideways_text_selects_the_same_way() {
        let mut upright = Vec::new();
        row(&mut upright, "alpha beta gamma", 0.1, 0.1);
        line_break(&mut upright);
        row(&mut upright, "second line", 0.1, 0.15);
        for turns in 1..4 {
            let turned = |(x, y): (f32, f32)| {
                let point = NormalizedRect {
                    x,
                    y,
                    width: 0.0,
                    height: 0.0,
                }
                .rotated(turns);
                (point.x, point.y)
            };
            let page = PageText::new(
                upright
                    .iter()
                    .map(|char| TextChar {
                        bounds: char.bounds.map(|bounds| bounds.rotated(turns)),
                        ..*char
                    })
                    .collect(),
            );
            let range = page.between(turned((0.161, 0.11)), turned((0.159, 0.16)));
            assert_eq!(page.text(range.clone()), "beta gamma\r\nsecond", "{turns}");
            assert_eq!(page.text(page.word_at(turned((0.12, 0.11)))), "alpha");
            let first = page.highlights(range)[0].rotated(4 - turns);
            assert!((first.x - 0.16).abs() < 1e-4 && (first.height - 0.02).abs() < 1e-4);
        }
    }

    #[test]
    fn lines_listed_from_last_to_first_are_put_in_reading_order() {
        let mut chars = Vec::new();
        for (index, text) in ["third", "second", "first"].into_iter().enumerate() {
            row(&mut chars, text, 0.1, 0.3 - index as f32 * 0.1);
            line_break(&mut chars);
        }
        let page = PageText::new(chars);
        assert_eq!(page.text(page.all()), "first\r\nsecond\r\nthird");
        assert_eq!(
            page.text(page.between((0.0, 0.0), (0.16, 0.21))),
            "first\r\nsecond"
        );
        assert_eq!(page.highlights(page.all()).len(), 3);
    }

    #[test]
    fn words_follow_letters_and_leave_spaces_and_punctuation() {
        let mut chars = Vec::new();
        row(&mut chars, "Račun št_7, plačan.", 0.1, 0.1);
        let page = PageText::new(chars);
        for (x, expected) in [
            (0.105, "Račun"),
            (0.145, "Račun"),
            (0.165, "št_7"),
            (0.205, ","),
            (0.225, "plačan"),
        ] {
            assert_eq!(page.text(page.word_at((x, 0.11))), expected, "{x}");
        }
        assert!(page.word_at((0.155, 0.11)).is_empty());
        assert!(page.word_at((0.105, 0.5)).is_empty());
        assert!(PageText::default().word_at((0.5, 0.5)).is_empty());
        assert!(
            PageText::default()
                .between((0.0, 0.0), (1.0, 1.0))
                .is_empty()
        );
    }
}
