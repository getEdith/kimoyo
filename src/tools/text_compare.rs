use std::fmt::Write as _;

use similar::algorithms::{Capture, Compact, IdentifyDistinct, Replace, myers, patience};
use similar::{ChangeTag, DiffOp, DiffableStr, group_diff_ops};

#[derive(Clone, Copy)]
pub enum Method {
    Myers,
    Patience,
}

pub struct Comparison<'a> {
    before: Vec<&'a str>,
    after: Vec<&'a str>,
    ops: Vec<DiffOp>,
}

impl<'a> Comparison<'a> {
    pub fn lines(before: &'a str, after: &'a str, method: Method) -> Self {
        Self::new(before.tokenize_lines(), after.tokenize_lines(), method)
    }

    pub fn words(before: &'a str, after: &'a str, method: Method) -> Self {
        Self::new(before.tokenize_words(), after.tokenize_words(), method)
    }

    pub fn chars(before: &'a str, after: &'a str, method: Method) -> Self {
        Self::new(before.tokenize_chars(), after.tokenize_chars(), method)
    }

    fn new(before: Vec<&'a str>, after: Vec<&'a str>, method: Method) -> Self {
        let ops = if before == after {
            unchanged(before.len())
        } else {
            changed(&before, &after, method)
        };
        Self { before, after, ops }
    }

    pub fn changes(&self) -> impl Iterator<Item = (ChangeTag, &'a str)> + use<'_, 'a> {
        changes(&self.ops, &self.before, &self.after)
    }

    pub fn added_and_removed(&self) -> (usize, usize) {
        self.changes()
            .fold((0, 0), |(added, removed), (tag, _)| match tag {
                ChangeTag::Insert => (added + 1, removed),
                ChangeTag::Delete => (added, removed + 1),
                ChangeTag::Equal => (added, removed),
            })
    }

    pub fn ratio(&self) -> f32 {
        similar::diff_ratio(&self.ops, self.before.len(), self.after.len())
    }

    pub fn unified(&self, context: usize, before_name: &str, after_name: &str) -> String {
        let mut out = String::new();
        for hunk in group_diff_ops(self.ops.clone(), context) {
            let (Some(first), Some(last)) = (hunk.first(), hunk.last()) else {
                continue;
            };
            if out.is_empty() {
                let _ = writeln!(out, "--- {before_name}\n+++ {after_name}");
            }
            let _ = writeln!(
                out,
                "@@ -{} +{} @@",
                line_range(first.old_range().start, last.old_range().end),
                line_range(first.new_range().start, last.new_range().end),
            );
            for (tag, value) in changes(&hunk, &self.before, &self.after) {
                let _ = write!(out, "{tag}{value}");
                if !value.ends_with(['\r', '\n']) {
                    out.push_str("\n\\ No newline at end of file\n");
                }
            }
        }
        out
    }
}

fn unchanged(len: usize) -> Vec<DiffOp> {
    if len == 0 {
        return Vec::new();
    }
    vec![DiffOp::Equal {
        old_index: 0,
        new_index: 0,
        len,
    }]
}

fn changed(before: &[&str], after: &[&str], method: Method) -> Vec<DiffOp> {
    let ids = IdentifyDistinct::<u32>::new(before, 0..before.len(), after, 0..after.len());
    let (old, new) = (ids.old_lookup(), ids.new_lookup());
    let (old_range, new_range) = (ids.old_range(), ids.new_range());
    let mut hook = Compact::new(Replace::new(Capture::new()), old, new);
    let Ok(()) = match method {
        Method::Myers => myers::diff(&mut hook, old, old_range, new, new_range),
        Method::Patience => patience::diff(&mut hook, old, old_range, new, new_range),
    };
    hook.into_inner().into_inner().into_ops()
}

fn changes<'s, 'a>(
    ops: &'s [DiffOp],
    before: &'s [&'a str],
    after: &'s [&'a str],
) -> impl Iterator<Item = (ChangeTag, &'a str)> + use<'s, 'a> {
    ops.iter().flat_map(move |op| {
        op.iter_changes(before, after)
            .map(|change| (change.tag(), change.value()))
    })
}

fn line_range(start: usize, end: usize) -> String {
    match end.saturating_sub(start) {
        1 => format!("{}", start + 1),
        0 => format!("{start},0"),
        count => format!("{},{count}", start + 1),
    }
}

#[cfg(test)]
mod tests {
    use similar::{Algorithm, TextDiff};

    use super::*;

    fn check(before: &str, after: &str) {
        for (method, algorithm) in [
            (Method::Myers, Algorithm::Myers),
            (Method::Patience, Algorithm::Patience),
        ] {
            let config = TextDiff::configure().algorithm(algorithm).clone();
            for (ours, theirs) in [
                (
                    Comparison::lines(before, after, method),
                    config.diff_lines(before, after),
                ),
                (
                    Comparison::words(before, after, method),
                    config.diff_words(before, after),
                ),
                (
                    Comparison::chars(before, after, method),
                    config.diff_chars(before, after),
                ),
            ] {
                assert_eq!(ours.ops, theirs.ops(), "{before:?} {after:?}");
                assert_eq!(ours.ratio().to_bits(), theirs.ratio().to_bits());
                assert!(
                    ours.changes().eq(theirs
                        .iter_all_changes()
                        .map(|change| (change.tag(), change.value())))
                );
            }
            let ours = Comparison::lines(before, after, method);
            let theirs = config.diff_lines(before, after);
            for context in [0, 1, 3, 1000] {
                assert_eq!(
                    ours.unified(context, "before", "after"),
                    theirs
                        .unified_diff()
                        .context_radius(context)
                        .header("before", "after")
                        .to_string(),
                    "{before:?} {after:?} context {context}"
                );
            }
        }
    }

    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % limit as u64) as usize
        }
    }

    #[test]
    fn matches_the_library_on_awkward_texts() {
        let long = "same long line ".repeat(400);
        let repeated = format!("{long}\n").repeat(150);
        let texts = [
            "",
            "\n",
            "\r\n",
            "\r",
            "a",
            "a\n",
            "a\r\n",
            "a\r\nb\r\nc",
            "a\nb\nc\n",
            "a\nb\nc",
            "a\rb\rc\r",
            "a \t b\n\n\n c",
            "a\u{a0}b\u{2003}c\u{2028}d\n",
            "e\u{301} \u{1f469}\u{200d}\u{1f4bb} \u{645}\u{631}\u{62d}\u{628}\u{627}\n\u{65e5}\u{672c}\u{8a9e}",
            "\u{feff}a\0b\n",
            &long,
        ];
        for before in texts {
            for after in texts {
                check(before, after);
            }
        }
        let moved = format!("first\n{repeated}middle\n{long}\nlast");
        for (before, after) in [
            (repeated.as_str(), moved.as_str()),
            (moved.as_str(), repeated.as_str()),
        ] {
            for (method, algorithm) in [
                (Method::Myers, Algorithm::Myers),
                (Method::Patience, Algorithm::Patience),
            ] {
                assert_eq!(
                    Comparison::lines(before, after, method).unified(3, "a", "b"),
                    TextDiff::configure()
                        .algorithm(algorithm)
                        .diff_lines(before, after)
                        .unified_diff()
                        .header("a", "b")
                        .to_string()
                );
            }
        }
    }

    #[test]
    fn matches_the_library_on_random_edits() {
        let pieces = [
            "a", "b", "c", " ", "\n", "\n", "\r\n", "\u{e9}", "word", "}\n",
        ];
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        for round in 0..400 {
            let length = [6, 40, 120, 500][round % 4];
            let before: Vec<&str> = (0..=random.below(length))
                .map(|_| pieces[random.below(pieces.len())])
                .collect();
            let mut after = before.clone();
            for _ in 0..random.below(1 + length / 4) {
                let at = random.below(after.len() + 1);
                match random.below(3) {
                    0 => after.insert(at, pieces[random.below(pieces.len())]),
                    1 if at < after.len() => drop(after.remove(at)),
                    _ => after.rotate_left(at),
                }
            }
            check(&before.concat(), &after.concat());
        }
    }

    #[test]
    fn matches_the_library_on_large_files() {
        let mut random = Random(42);
        let before: Vec<String> = (0..20_000)
            .map(|line| match random.below(4) {
                0 => "    }\n".to_owned(),
                1 => "\n".to_owned(),
                _ => format!("line {line} value {}\n", random.below(50)),
            })
            .collect();
        let mut after = before.clone();
        for _ in 0..600 {
            let at = random.below(after.len());
            match random.below(3) {
                0 => after[at] = "replaced\n".to_owned(),
                1 => drop(after.remove(at)),
                _ => after.insert(at, "    }\n".to_owned()),
            }
        }
        let (before, after) = (before.concat(), after.concat());
        for (method, algorithm) in [
            (Method::Myers, Algorithm::Myers),
            (Method::Patience, Algorithm::Patience),
        ] {
            assert_eq!(
                Comparison::lines(&before, &after, method).unified(3, "a", "b"),
                TextDiff::configure()
                    .algorithm(algorithm)
                    .diff_lines(&before, &after)
                    .unified_diff()
                    .header("a", "b")
                    .to_string()
            );
        }
    }
}
