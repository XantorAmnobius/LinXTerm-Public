//! Two texts side by side: the editor's comparison of a file with another one, and
//! of what was typed with what was last saved. Lines both have stay out of the answer, which is
//! only the differences: for each, its place on both sides and which line stands beside which, with
//! the part of the line that changed.
use serde::Serialize;
use std::collections::HashMap;

/// Above this many line pairs, a stretch without a line in common is given as one difference.
const MOST_PAIRS: usize = 4_000_000;
/// Lines of one difference are matched by likeness up to this many pairs, and in order above it.
const MOST_ALIKE: usize = 10_000;
/// The characters of a line looked at for the part that changed.
const MOST_IN_LINE: usize = 1_000;

/// Which characters of a line changed: where they start and end, in UTF-16 as the window counts.
pub type Changed = Vec<[usize; 2]>;

/// One line of a difference as shown: the number on each side, from 0, or none where one side has
/// no line for it.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Pair {
    pub left: Option<usize>,
    pub right: Option<usize>,
    pub left_changed: Changed,
    pub right_changed: Changed,
}

/// A run of lines that differ. A side without any has a count of 0, and its start says before
/// which line the other side's belong.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Block {
    pub left: usize,
    pub left_count: usize,
    pub right: usize,
    pub right_count: usize,
    pub pairs: Vec<Pair>,
}

/// The differences between two texts whose lines end in `\n`. With `ignore_space`, lines that
/// differ only in spaces and tabs count as the same.
pub fn compare(left: &str, right: &str, ignore_space: bool) -> Vec<Block> {
    let (a, b): (Vec<&str>, Vec<&str>) = (left.split('\n').collect(), right.split('\n').collect());
    // Each different line becomes a number, so that comparing two lines costs nothing.
    let mut known: HashMap<String, u32> = HashMap::new();
    let mut number = |line: &&str| {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let key = if ignore_space {
            line.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            line.to_owned()
        };
        let next = known.len() as u32;
        *known.entry(key).or_insert(next)
    };
    let x: Vec<u32> = a.iter().map(&mut number).collect();
    let y: Vec<u32> = b.iter().map(&mut number).collect();
    let mut same = Vec::new();
    match_lines(&x, &y, 0, 0, &mut same);
    let mut blocks = Vec::new();
    let (mut i, mut j) = (0, 0);
    same.push((a.len(), b.len()));
    for (at, to) in same {
        if at > i || to > j {
            blocks.push(Block {
                left: i,
                left_count: at - i,
                right: j,
                right_count: to - j,
                pairs: pair(&a[i..at], &b[j..to], i, j),
            });
        }
        (i, j) = (at + 1, to + 1);
    }
    blocks
}

/// Puts the lines both have in `same`, in order: the ends they share, then the lines each has just
/// once, and between those the longest run in common.
fn match_lines(x: &[u32], y: &[u32], left: usize, right: usize, same: &mut Vec<(usize, usize)>) {
    // Stretches still to look at, the first of them last. Those found are put in order at the end.
    let mut stretches = vec![(0..x.len(), 0..y.len())];
    while let Some((mut a, mut b)) = stretches.pop() {
        while !a.is_empty() && !b.is_empty() && x[a.start] == y[b.start] {
            same.push((left + a.start, right + b.start));
            a.start += 1;
            b.start += 1;
        }
        while !a.is_empty() && !b.is_empty() && x[a.end - 1] == y[b.end - 1] {
            a.end -= 1;
            b.end -= 1;
            same.push((left + a.end, right + b.end));
        }
        if a.is_empty() || b.is_empty() {
            continue;
        }
        let anchors = once_in_both(&x[a.clone()], &y[b.clone()]);
        if !anchors.is_empty() {
            let (mut from, mut to) = (a.start, b.start);
            for (i, j) in anchors {
                let (i, j) = (a.start + i, b.start + j);
                same.push((left + i, right + j));
                stretches.push((from..i, to..j));
                (from, to) = (i + 1, j + 1);
            }
            stretches.push((from..a.end, to..b.end));
        } else if a.len().saturating_mul(b.len()) <= MOST_PAIRS {
            for (i, j) in longest(&x[a.clone()], &y[b.clone()]) {
                same.push((left + a.start + i, right + b.start + j));
            }
        }
    }
    same.sort_unstable();
}

/// The lines found exactly once on each side, as far as they are in the same order on both.
fn once_in_both(x: &[u32], y: &[u32]) -> Vec<(usize, usize)> {
    let mut seen: HashMap<u32, (usize, usize, usize, usize)> = HashMap::new();
    for (i, line) in x.iter().enumerate() {
        let entry = seen.entry(*line).or_default();
        (entry.0, entry.1) = (entry.0 + 1, i);
    }
    for (j, line) in y.iter().enumerate() {
        if let Some(entry) = seen.get_mut(line) {
            (entry.2, entry.3) = (entry.2 + 1, j);
        }
    }
    let mut pairs: Vec<(usize, usize)> = seen
        .into_values()
        .filter(|(l, _, r, _)| *l == 1 && *r == 1)
        .map(|(_, i, _, j)| (i, j))
        .collect();
    pairs.sort_unstable();
    // The longest rising run of places on the right, by patience sorting.
    let mut tops: Vec<usize> = Vec::new();
    let mut before = vec![usize::MAX; pairs.len()];
    for (n, (_, j)) in pairs.iter().enumerate() {
        let pile = tops.partition_point(|top| pairs[*top].1 < *j);
        if pile > 0 {
            before[n] = tops[pile - 1];
        }
        if pile == tops.len() {
            tops.push(n);
        } else {
            tops[pile] = n;
        }
    }
    let mut run = Vec::new();
    let mut at = tops.last().copied().unwrap_or(usize::MAX);
    while at != usize::MAX {
        run.push(pairs[at]);
        at = before[at];
    }
    run.reverse();
    run
}

/// The longest common subsequence of two short lists, as places on both sides.
fn longest<T: PartialEq>(x: &[T], y: &[T]) -> Vec<(usize, usize)> {
    let width = y.len() + 1;
    let mut table = vec![0u32; (x.len() + 1) * width];
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            table[i * width + j] = if x[i] == y[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j, mut found) = (0, 0, Vec::new());
    while i < x.len() && j < y.len() {
        if x[i] == y[j] {
            found.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    found
}

/// Sets the lines of one difference beside each other: those alike together, in order, and the rest
/// on a line of their own.
fn pair(a: &[&str], b: &[&str], left: usize, right: usize) -> Vec<Pair> {
    let mut beside: Vec<(usize, usize)> = Vec::new();
    if !a.is_empty() && !b.is_empty() && a.len() * b.len() <= MOST_ALIKE {
        // The pairs whose likeness adds up to the most.
        let (words, others): (Vec<_>, Vec<_>) = (
            a.iter().map(|l| parts(l)).collect(),
            b.iter().map(|l| parts(l)).collect(),
        );
        let alike: Vec<Vec<u32>> = words
            .iter()
            .map(|x| others.iter().map(|y| likeness(x, y)).collect())
            .collect();
        let width = b.len() + 1;
        let mut best = vec![0u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                let together = if alike[i][j] > 0 {
                    alike[i][j] + best[(i + 1) * width + j + 1]
                } else {
                    0
                };
                best[i * width + j] = together
                    .max(best[(i + 1) * width + j])
                    .max(best[i * width + j + 1]);
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            let here = best[i * width + j];
            if alike[i][j] > 0 && here == alike[i][j] + best[(i + 1) * width + j + 1] {
                beside.push((i, j));
                (i, j) = (i + 1, j + 1);
            } else if here == best[(i + 1) * width + j] {
                i += 1;
            } else {
                j += 1;
            }
        }
    } else {
        beside.extend((0..a.len().min(b.len())).map(|n| (n, n)));
    }
    beside.push((a.len(), b.len()));
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (at, to) in beside {
        // Lines with nothing alike share a row too, which keeps a difference short.
        for n in 0..(at - i).max(to - j) {
            out.push(Pair {
                left: (i + n < at).then_some(left + i + n),
                right: (j + n < to).then_some(right + j + n),
                left_changed: Vec::new(),
                right_changed: Vec::new(),
            });
        }
        if at < a.len() && to < b.len() {
            let (left_changed, right_changed) = changed(a[at], b[to]);
            out.push(Pair {
                left: Some(left + at),
                right: Some(right + to),
                left_changed,
                right_changed,
            });
        }
        (i, j) = (at + 1, to + 1);
    }
    out
}

/// A line's words, and every other character by itself.
fn parts(line: &str) -> Vec<&str> {
    let line = match line.char_indices().nth(MOST_IN_LINE) {
        Some((end, _)) => &line[..end],
        None => line,
    };
    let mut out = Vec::new();
    let mut word: Option<usize> = None;
    for (at, c) in line.char_indices() {
        if c.is_alphanumeric() || c == '_' {
            word.get_or_insert(at);
            continue;
        }
        if let Some(from) = word.take() {
            out.push(&line[from..at]);
        }
        out.push(&line[at..at + c.len_utf8()]);
    }
    if let Some(from) = word {
        out.push(&line[from..]);
    }
    out
}

/// How much two lines have in common, from 1 to 100; 0 where it is too little to call them one line
/// that changed.
fn likeness(a: &[&str], b: &[&str]) -> u32 {
    let length =
        |parts: &[&str]| -> usize { parts.iter().map(|p| p.trim().len()).sum::<usize>().max(1) };
    let mut counts: HashMap<&str, i32> = HashMap::new();
    for part in a {
        *counts.entry(part).or_default() += 1;
    }
    let mut shared = 0;
    for part in b {
        if let Some(left) = counts.get_mut(part).filter(|n| **n > 0) {
            *left -= 1;
            shared += part.trim().len();
        }
    }
    let share = (200 * shared / (length(a) + length(b))) as u32;
    if share >= 40 {
        share
    } else {
        0
    }
}

/// What changed between two lines that belong together. Small gaps between two changes are part of
/// them, so that a rewritten stretch reads as one.
fn changed(a: &str, b: &str) -> (Changed, Changed) {
    let (x, y) = (parts(a), parts(b));
    let start = x.iter().zip(&y).take_while(|(l, r)| l == r).count();
    let end = x[start..]
        .iter()
        .rev()
        .zip(y[start..].iter().rev())
        .take_while(|(l, r)| l == r)
        .count();
    let (inner_x, inner_y) = (&x[start..x.len() - end], &y[start..y.len() - end]);
    let mut kept: Vec<(usize, usize)> = (0..start).map(|n| (n, n)).collect();
    if inner_x.len() * inner_y.len() <= 160_000 {
        kept.extend(
            longest(inner_x, inner_y)
                .into_iter()
                .map(|(i, j)| (start + i, start + j)),
        );
    }
    kept.extend((0..end).map(|n| (x.len() - end + n, y.len() - end + n)));
    let (left, right) = kept.into_iter().unzip::<_, _, Vec<_>, Vec<_>>();
    (ranges(&x, &left, a), ranges(&y, &right, b))
}

fn ranges(parts: &[&str], kept: &[usize], line: &str) -> Changed {
    let mut out: Changed = Vec::new();
    let (mut at, mut next, mut gap) = (0, kept.iter().peekable(), usize::MAX);
    for (n, part) in parts.iter().enumerate() {
        let length = part.encode_utf16().count();
        if next.peek() == Some(&&n) {
            next.next();
            gap = gap.saturating_add(if part.trim().is_empty() { 0 } else { length });
        } else {
            match out.last_mut() {
                Some(last) if gap <= 1 => last[1] = at + length,
                _ => out.push([at, at + length]),
            }
            gap = 0;
        }
        at += length;
    }
    // What lies past the characters looked at counts as changed, as it was not compared.
    let whole = line.encode_utf16().count();
    if whole > at {
        out.push([at, whole]);
    }
    out
}
