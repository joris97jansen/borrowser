//! Break opportunities shared by document layout and intrinsic sizing.

use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RunItem {
    Start,
    End,
    Space,
    Word,
    Atomic,
    ForcedBreak,
}

pub(super) struct Run {
    /// Boundary and whitespace tokens precede the content. On a wrap, tokens
    /// before this split stay on the old line and the space is discarded.
    pub(super) split: usize,
    pub(super) content: Range<usize>,
    pub(super) forced: bool,
}

pub(super) fn document_runs(items: &[RunItem]) -> Vec<Run> {
    use RunItem::*;

    let mut runs: Vec<Run> = Vec::new();
    let mut previous = None;
    let mut end = 0;
    for (index, &item) in items.iter().enumerate() {
        if !matches!(item, Word | Atomic | ForcedBreak) {
            continue;
        }
        let gap = &items[end..index];
        // A forced break terminates the current run. Reserve any immediately
        // following closing edges when testing that run against the line width.
        let extends_run = (previous == Some(Word) && item == Word && !gap.contains(&Space))
            || (item == ForcedBreak && matches!(previous, Some(Word | Atomic)));
        if extends_run {
            let run = runs.last_mut().expect("previous run");
            run.content.end = index + 1;
            run.forced = item == ForcedBreak;
        } else {
            runs.push(Run {
                split: end + split_gap(gap, previous),
                content: index..index + 1,
                forced: item == ForcedBreak,
            });
        }
        previous = Some(item);
        end = index + 1;
    }

    // Final boundaries still have dimensions even when there is no following
    // word. After a forced break only the immediately closing boxes stay on
    // the forced line.
    runs.push(Run {
        split: match previous {
            None => 0,
            Some(ForcedBreak) => end + split_gap(&items[end..], previous),
            _ => items.len(),
        },
        content: items.len()..items.len(),
        forced: false,
    });
    runs
}

fn split_gap(gap: &[RunItem], previous: Option<RunItem>) -> usize {
    use RunItem::*;

    if previous.is_none() {
        return 0;
    }
    if previous == Some(ForcedBreak) {
        return gap.iter().take_while(|&&item| item == End).count();
    }

    // Close boxes from the old word and keep openings with the new word.
    // Where several splits share the shallowest depth, prefer the one
    // nearest the collapsible space (or the start of the gap around atomics).
    let preferred = gap.iter().position(|&item| item == Space).unwrap_or(0);
    let mut depth = 0isize;
    let mut best = (depth, preferred, 0);
    for (index, &item) in gap.iter().enumerate() {
        depth += match item {
            Start => 1,
            End => -1,
            _ => 0,
        };
        let split = index + 1;
        best = best.min((depth, preferred.abs_diff(split), split));
    }
    best.2
}
