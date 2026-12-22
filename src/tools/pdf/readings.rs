use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use hayro::kurbo::Rect;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::locate::{PageText, Piece, Quad};

const EDGE_LINES: usize = 4;

pub type Spans<'a> = &'a dyn Fn(&str) -> Vec<Range<usize>>;

fn symbol(c: char) -> char {
    let code = u32::from(c);
    let low = (code & 0xFF) as u8;
    let known = matches!(code >> 8, 0xF0 | 0xF7) && low >= 0x20;
    if known { char::from(low) } else { c }
}

fn common_form(c: char) -> Option<char> {
    match c {
        '\u{ad}'
        | '\u{200b}'..='\u{200d}'
        | '\u{2060}'
        | '\u{feff}'
        | '\u{2c6}'
        | '\u{2c7}'
        | '\u{2c9}' => None,
        '`'
        | '\u{2b9}'
        | '\u{2bb}'..='\u{2bd}'
        | '\u{2018}'
        | '\u{2019}'
        | '\u{201b}'
        | '\u{2032}' => Some('\''),
        '\u{201c}' | '\u{201d}' | '\u{201f}' => Some('"'),
        '\u{2010}'..='\u{2015}' | '\u{2043}' | '\u{2212}' => Some('-'),
        '\u{131}' => Some('i'),
        '\u{237}' => Some('j'),
        _ => Some(c),
    }
}

pub fn fold(text: &str) -> String {
    text.chars()
        .map(symbol)
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .filter_map(common_form)
        .collect()
}

#[derive(Clone, Default)]
struct Reading {
    text: String,
    owners: Vec<Option<usize>>,
    lines: HashMap<usize, usize>,
}

impl Reading {
    fn push(&mut self, c: char, owner: Option<usize>) {
        self.text.push(c);
        self.owners.extend(std::iter::repeat_n(owner, c.len_utf8()));
    }

    fn slice(&self, range: Range<usize>) -> Self {
        Self {
            text: self.text[range.clone()].to_owned(),
            owners: self.owners[range].to_vec(),
            lines: self.lines.clone(),
        }
    }

    fn trimmed(&self) -> Self {
        let start = self.text.len() - self.text.trim_start().len();
        let end = self.text.trim_end().len();
        self.slice(start..end.max(start))
    }

    fn joined_at_hyphens(&self, keep: bool) -> Self {
        let chars: Vec<(usize, char)> = self.text.char_indices().collect();
        let mut out = Self {
            lines: self.lines.clone(),
            ..Self::default()
        };
        let letter = |at: Option<usize>| {
            at.and_then(|at| chars.get(at))
                .is_some_and(|(_, c)| c.is_alphanumeric())
        };
        let mut at = 0;
        while let Some((offset, c)) = chars.get(at).copied() {
            let breaks = is_hyphen(c)
                && letter(at.checked_sub(1))
                && chars.get(at + 1).is_some_and(|(_, next)| *next == ' ')
                && letter(Some(at + 2));
            if !breaks || keep {
                out.push(c, self.owners[offset]);
            }
            at += if breaks { 2 } else { 1 };
        }
        out
    }
}

pub struct Found {
    pub text: String,
    pub quads: Vec<Quad>,
    pub unmeasured: bool,
    members: HashSet<usize>,
}

struct Edge {
    column: usize,
    reading: Reading,
}

pub struct Readings<'a> {
    page: &'a PageText,
    marks: Vec<usize>,
    twins: HashMap<usize, Vec<usize>>,
    variants: Vec<Reading>,
    heads: Vec<Edge>,
    tails: Vec<Edge>,
}

impl<'a> Readings<'a> {
    pub fn new(page: &'a PageText) -> Self {
        let pieces = &page.pieces;
        let folded: Vec<String> = pieces.iter().map(|piece| fold_piece(&piece.text)).collect();
        let twins = twins(pieces);
        let copies: HashSet<usize> = twins.values().flatten().copied().collect();
        let mut placed: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (index, line) in page.line_of.iter().enumerate() {
            if !copies.contains(&index) {
                placed.entry(*line).or_default().push(index);
            }
        }
        let mut placed: Vec<Vec<usize>> = placed.into_values().collect();
        for row in &mut placed {
            row.sort_by(|a, b| pieces[*a].x.total_cmp(&pieces[*b].x));
        }
        let columns = columns(pieces, &placed);
        let single: Vec<usize> = (0..pieces.len())
            .filter(|index| !copies.contains(index))
            .collect();
        let all: Vec<usize> = (0..pieces.len()).collect();
        let stacked: Vec<Vec<usize>> = columns.iter().flatten().cloned().collect();
        let mut readings = vec![Reading {
            text: page.text.clone(),
            owners: page.owners.clone(),
            lines: page.line_of.iter().copied().enumerate().collect(),
        }];
        for rows in [placed, drawn(pieces, &single), drawn(pieces, &all), stacked] {
            readings.push(assemble(pieces, &folded, &rows));
        }
        let mut variants = Vec::new();
        let mut known = HashSet::new();
        for reading in readings {
            for next in [
                reading.joined_at_hyphens(false),
                reading.joined_at_hyphens(true),
                reading,
            ]
            .into_iter()
            .rev()
            {
                if known.insert(next.text.clone()) {
                    variants.push(next);
                }
            }
        }
        let edges = |last: bool| -> Vec<Edge> {
            columns
                .iter()
                .enumerate()
                .flat_map(|(column, rows)| {
                    let skip = if last {
                        rows.len().saturating_sub(EDGE_LINES)
                    } else {
                        0
                    };
                    rows.iter()
                        .skip(skip)
                        .take(EDGE_LINES)
                        .map(move |row| (column, row))
                })
                .map(|(column, row)| Edge {
                    column,
                    reading: assemble(pieces, &folded, std::slice::from_ref(row)).trimmed(),
                })
                .collect()
        };
        let marks = (0..pieces.len())
            .filter(|index| {
                let piece = &pieces[*index];
                piece.ink.is_some()
                    && !piece.text.trim().is_empty()
                    && folded[*index].trim().is_empty()
            })
            .collect();
        Self {
            marks,
            heads: edges(false),
            tails: edges(true),
            page,
            twins,
            variants,
        }
    }

    fn found(&self, reading: &Reading, range: Range<usize>) -> Option<Found> {
        let mut by_line: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut members = HashSet::new();
        for owner in reading.owners.get(range.clone())?.iter().flatten() {
            let line = reading.lines.get(owner).copied().unwrap_or_default();
            let copies = self.twins.get(owner).into_iter().flatten();
            for index in std::iter::once(owner).chain(copies) {
                let piece = &self.page.pieces[*index];
                let drawn = piece.ink.is_some() || !piece.text.trim().is_empty();
                if drawn && members.insert(*index) {
                    by_line.entry(line).or_default().push(*index);
                }
            }
        }
        for row in by_line.values_mut() {
            for mark in &self.marks {
                let near = row.iter().any(|index| self.touches(*mark, *index));
                if near && members.insert(*mark) {
                    row.push(*mark);
                }
            }
        }
        let quads: Vec<Quad> = by_line
            .into_values()
            .flat_map(|row| self.runs(row))
            .filter_map(|run| self.page.cover(&run))
            .collect();
        (!quads.is_empty()).then(|| Found {
            text: reading.text[range].to_owned(),
            quads,
            unmeasured: members
                .iter()
                .any(|index| self.page.pieces[*index].ink.is_none()),
            members,
        })
    }

    fn touches(&self, mark: usize, letter: usize) -> bool {
        let (mark, letter) = (&self.page.pieces[mark], &self.page.pieces[letter]);
        let around = Rect::new(
            letter.x - 0.2 * letter.size,
            letter.y - 1.2 * letter.size,
            letter.x + letter.advance + 0.2 * letter.size,
            letter.y + 0.4 * letter.size,
        );
        mark.angle == letter.angle
            && mark
                .ink
                .is_some_and(|ink| ink.intersect(around).area() > 0.0)
    }

    fn runs(&self, mut row: Vec<usize>) -> Vec<Vec<usize>> {
        let pieces = &self.page.pieces;
        row.sort_by(|a, b| pieces[*a].x.total_cmp(&pieces[*b].x));
        let mut runs: Vec<Vec<usize>> = Vec::new();
        let mut end = f64::NEG_INFINITY;
        for index in row {
            let piece = &pieces[index];
            match runs.last_mut() {
                Some(run) if piece.x - end <= 1.5 * piece.size => run.push(index),
                _ => runs.push(vec![index]),
            }
            end = end.max(piece.x + piece.advance);
        }
        runs
    }

    pub fn find(&self, spans: Spans<'_>, wraps: bool) -> Vec<Found> {
        let mut seen: HashSet<usize> = HashSet::new();
        let mut all = Vec::new();
        for reading in &self.variants {
            for range in spans(&reading.text) {
                let Some(found) = self.found(reading, range) else {
                    continue;
                };
                if !found.members.is_subset(&seen) {
                    seen.extend(&found.members);
                    all.push(found);
                }
            }
        }
        if wraps {
            for tail in &self.tails {
                for head in self.heads.iter().filter(|head| head.column > tail.column) {
                    for (before, after) in straddling(&tail.reading, &head.reading, spans) {
                        let (Some(mut left), Some(right)) = (
                            self.found(&tail.reading, before),
                            self.found(&head.reading, after),
                        ) else {
                            continue;
                        };
                        left.members.extend(&right.members);
                        if !left.members.is_subset(&seen) {
                            seen.extend(&left.members);
                            left.text = format!("{} {}", left.text, right.text);
                            left.quads.extend(right.quads);
                            left.unmeasured |= right.unmeasured;
                            all.push(left);
                        }
                    }
                }
            }
        }
        all
    }

    pub fn find_across(&self, next: &Readings<'_>, spans: Spans<'_>) -> Vec<(Found, Found)> {
        let mut all = Vec::new();
        for tail in &self.tails {
            for head in &next.heads {
                for (before, after) in straddling(&tail.reading, &head.reading, spans) {
                    all.extend(
                        self.found(&tail.reading, before)
                            .zip(next.found(&head.reading, after)),
                    );
                }
            }
        }
        all
    }
}

fn is_hyphen(c: char) -> bool {
    matches!(c, '-' | '\u{2010}' | '\u{ad}')
}

fn fold_piece(text: &str) -> String {
    if text.contains('\u{ad}') {
        return text.to_owned();
    }
    let folded = fold(text);
    if folded.trim().is_empty() && !text.trim().is_empty() {
        String::new()
    } else {
        folded
    }
}

fn twins(pieces: &[Piece]) -> HashMap<usize, Vec<usize>> {
    let mut kept: HashMap<(i32, &str), Vec<usize>> = HashMap::new();
    let mut twins: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, piece) in pieces.iter().enumerate() {
        if piece.text.trim().is_empty() {
            continue;
        }
        let known = kept.entry((piece.angle, piece.text.as_str())).or_default();
        let original = known.iter().rev().copied().find(|other| {
            let other = &pieces[*other];
            let size = piece.size.min(other.size);
            let (dx, dy) = ((piece.x - other.x).abs(), (piece.y - other.y).abs());
            let neighbour = dy < 0.02 * size && (dx - other.advance).abs() < 0.15 * other.advance;
            dx <= 0.35 * size && dy <= 0.35 * size && !neighbour
        });
        match original {
            Some(original) => twins.entry(original).or_default().push(index),
            None => known.push(index),
        }
    }
    twins
}

fn drawn(pieces: &[Piece], order: &[usize]) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut previous: Option<&Piece> = None;
    for index in order {
        let piece = &pieces[*index];
        let follows = previous.is_some_and(|before| {
            let size = before.size.max(piece.size);
            before.angle == piece.angle
                && (piece.y - before.y).abs() <= 0.45 * size
                && piece.x >= before.x - 0.5 * size
        });
        match rows.last_mut() {
            Some(row) if follows => row.push(*index),
            _ => rows.push(vec![*index]),
        }
        previous = Some(piece);
    }
    rows
}

fn columns(pieces: &[Piece], rows: &[Vec<usize>]) -> Vec<Vec<Vec<usize>>> {
    let mut columns: Vec<(i32, f64, Vec<Vec<usize>>)> = Vec::new();
    for row in rows {
        let mut parts: Vec<Vec<usize>> = Vec::new();
        let mut end = f64::NEG_INFINITY;
        for index in row {
            let piece = &pieces[*index];
            if piece.text.trim().is_empty() {
                continue;
            }
            match parts.last_mut() {
                Some(part) if piece.x - end <= 1.2 * piece.size => part.push(*index),
                _ => parts.push(vec![*index]),
            }
            end = piece.x + piece.advance;
        }
        for part in parts {
            let first = &pieces[part[0]];
            let near = columns.iter_mut().find(|(angle, left, _)| {
                *angle == first.angle && (left - first.x).abs() <= 3.0 * first.size
            });
            match near {
                Some((_, _, lines)) => lines.push(part),
                None => columns.push((first.angle, first.x, vec![part])),
            }
        }
    }
    columns.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    columns.into_iter().map(|(_, _, lines)| lines).collect()
}

fn assemble(pieces: &[Piece], folded: &[String], rows: &[Vec<usize>]) -> Reading {
    let mut out = Reading::default();
    for (line, row) in rows.iter().enumerate() {
        if !out.text.is_empty() && !out.text.ends_with(' ') {
            out.push(' ', None);
        }
        let gaps: Vec<f64> = row
            .windows(2)
            .map(|pair| {
                let (a, b) = (&pieces[pair[0]], &pieces[pair[1]]);
                (b.x - a.x - a.advance) / a.size.min(b.size)
            })
            .collect();
        for (at, index) in row.iter().enumerate() {
            out.lines.insert(*index, line);
            if let Some(gap) = at.checked_sub(1).map(|before| gaps[before]) {
                let paced = [at.checked_sub(2), Some(at)]
                    .into_iter()
                    .flatten()
                    .filter_map(|other| gaps.get(other))
                    .any(|other| (other - gap).abs() < 0.1);
                let apart = gap < -1.0 || (gap > 0.18 && !paced);
                if apart && !out.text.ends_with(' ') {
                    out.push(' ', None);
                }
            }
            for c in folded[*index].chars() {
                if c.is_whitespace() {
                    if !out.text.ends_with(' ') && !out.text.is_empty() {
                        out.push(' ', Some(*index));
                    }
                } else if c == '\u{ad}' {
                    if at + 1 == row.len() || out.text.ends_with(|c: char| c.is_ascii_digit()) {
                        out.push('-', Some(*index));
                    }
                } else if !c.is_control() {
                    out.push(c, Some(*index));
                }
            }
        }
    }
    out
}

fn straddling(
    tail: &Reading,
    head: &Reading,
    spans: Spans<'_>,
) -> Vec<(Range<usize>, Range<usize>)> {
    let mut joins = vec![(tail.text.len(), " ")];
    if let Some((at, _)) = tail
        .text
        .char_indices()
        .next_back()
        .filter(|(_, c)| is_hyphen(*c))
    {
        joins.push((at, ""));
        joins.push((tail.text.len(), ""));
    }
    let mut pairs = Vec::new();
    for (end, gap) in joins {
        let text = format!("{}{gap}{}", &tail.text[..end], head.text);
        let start = end + gap.len();
        for range in spans(&text) {
            if range.start < end && range.end > start {
                pairs.push((range.start..end, 0..range.end - start));
            }
        }
    }
    pairs
}
