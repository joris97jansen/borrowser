//! Break opportunities shared by document layout and intrinsic sizing.

use std::ops::Range;

use css::values::WhiteSpace;

use super::breaks::SoftBreak;
use super::whitespace::allows_wrap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PreservedSpace {
    NoWrap,
    PreWrap,
    BreakSpaces,
}

impl PreservedSpace {
    pub(super) fn from_white_space(mode: WhiteSpace) -> Self {
        match mode {
            WhiteSpace::PreWrap => Self::PreWrap,
            WhiteSpace::BreakSpaces => Self::BreakSpaces,
            _ => Self::NoWrap,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RunItem {
    Start(bool),
    End,
    Space { wraps: bool },
    Preserved(PreservedSpace, bool),
    Word(Option<SoftBreak>),
    Atomic,
    ForcedBreak,
}

pub(super) struct Run {
    /// Boundary and whitespace tokens precede the content. On a wrap, tokens
    /// before this split stay on the old line and the space is discarded.
    pub(super) split: usize,
    pub(super) content: Range<usize>,
    pub(super) forced: bool,
    pub(super) opportunity: Option<SoftBreak>,
}

pub(super) fn document_runs(items: &[RunItem], owner_mode: WhiteSpace) -> Vec<Run> {
    use RunItem::*;

    let mut runs: Vec<Run> = Vec::new();
    let mut previous = None;
    let mut end = 0;
    let mut wraps = vec![allows_wrap(owner_mode)];
    let mut common = 0;
    for (index, &item) in items.iter().enumerate() {
        match item {
            Start(wrap) => {
                wraps.push(wrap);
                continue;
            }
            End => {
                wraps.pop();
                common = common.min(wraps.len() - 1);
                continue;
            }
            Space { .. } => continue,
            _ => {}
        }

        let gap = &items[end..index];
        let soft_break = if gap.contains(&Space { wraps: true }) {
            Some(SoftBreak::Space)
        } else if matches!(previous, Some(Preserved(PreservedSpace::BreakSpaces, true)))
            || (previous == Some(Preserved(PreservedSpace::PreWrap, true))
                && !matches!(item, Preserved(..)))
        {
            Some(SoftBreak::PreservedSpace)
        } else if (previous == Some(Atomic) || item == Atomic) && wraps[common] {
            Some(SoftBreak::Atomic)
        } else if let Word(before) = item {
            before
        } else {
            None
        };
        // A forced break terminates the current run. Reserve any immediately
        // following closing edges when testing that run against the line width.
        let extends_run = matches!(previous, Some(Word(_) | Atomic | Preserved(..)))
            && (item == ForcedBreak || soft_break.is_none());
        if extends_run {
            let run = runs.last_mut().expect("previous run");
            run.content.end = index + 1;
            run.forced = item == ForcedBreak;
        } else {
            runs.push(Run {
                split: end + split_gap(gap, previous),
                content: index..index + 1,
                forced: item == ForcedBreak,
                opportunity: matches!(previous, Some(Word(_) | Atomic | Preserved(..)))
                    .then_some(soft_break)
                    .flatten(),
            });
        }
        common = wraps.len() - 1;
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
        opportunity: None,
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
    let preferred = gap
        .iter()
        .position(|item| matches!(item, Space { .. }))
        .unwrap_or(0);
    let mut depth = 0isize;
    let mut best = (depth, preferred, 0);
    for (index, &item) in gap.iter().enumerate() {
        depth += match item {
            Start(_) => 1,
            End => -1,
            _ => 0,
        };
        let split = index + 1;
        best = best.min((depth, preferred.abs_diff(split), split));
    }
    best.2
}
