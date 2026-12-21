//! Bounded, passive image evidence. Only fixed labels and numeric facts
//! cross this boundary. In particular no texture or authored strings do.
use std::fmt::{self, Write};

use egui::Rect;

use super::ImageFailure;

const ROWS: usize = 64;
const SCRATCH: usize = 1024;
const LIMIT: usize = 16 * 1024;

#[derive(Debug)]
pub(super) enum Outcome {
    Drawn,
    Missing,
    Suppressed,
    Loading,
    Decoding,
    Failed(ImageFailure),
    Empty,
    Clipped,
    Invisible,
    Invalid,
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(reason) => write!(f, "Failed({reason:?})"),
            other => write!(f, "{other:?}"),
        }
    }
}

#[derive(Debug)]
pub(super) enum Alt {
    Absent,
    Empty,
    Present,
}

pub(super) struct Row {
    pub poster: bool,
    pub owner: Option<u16>,
    pub inline: bool,
    pub alt: Alt,
    pub raster: Option<[u32; 2]>,
    pub destination: Option<Rect>,
    pub clip: Option<Rect>,
    pub outcome: Outcome,
}

#[derive(Default)]
pub struct ImageTrace {
    rows: Vec<Row>,
    seen: usize,
    unplaced: usize,
    unavailable: bool,
}

impl ImageTrace {
    pub(super) fn finish(&mut self, unplaced: Option<usize>) {
        if let Some(count) = unplaced {
            self.unplaced = count;
        } else {
            self.unavailable = true;
        }
    }

    pub(super) fn record(&mut self, row: Row) {
        self.seen = self.seen.saturating_add(1);
        if self.unavailable || self.rows.len() == ROWS {
            return;
        }
        if self.rows.is_empty() && self.rows.try_reserve_exact(ROWS).is_err() {
            self.unavailable = true;
            return;
        }
        self.rows.push(row);
    }

    /// Coordinates are egui logical points in this accepted viewport pass.
    /// Allocation failure is reported separately from an empty frame.
    pub fn snapshot(&self) -> Option<String> {
        let mut out = String::new();
        out.try_reserve_exact(LIMIT).ok()?;
        out.push_str("image-paint v1 viewport-points\n");
        let mut line = String::new();
        line.try_reserve_exact(SCRATCH).ok()?;
        let mut written = 0;
        for (index, row) in self.rows.iter().enumerate() {
            line.clear();
            let placement = if row.inline { "inline" } else { "box" };
            let role = if row.poster { "poster" } else { "image" };
            let fallback = if row.poster && !matches!(row.outcome, Outcome::Drawn) {
                "transparent "
            } else {
                ""
            };
            let mut bounded = Line(&mut line);
            if writeln!(
                bounded,
                "{role}[{index}] owner={:?} {placement} {fallback}{} alt={:?} raster={:?} destination={} clip={}",
                row.owner,
                row.outcome,
                row.alt,
                row.raster,
                Geometry(row.destination),
                Geometry(row.clip)
            ).is_err()
                || out.len() + line.len() > LIMIT - SCRATCH {
                break;
            }
            out.push_str(&line);
            written = index + 1;
        }
        writeln!(
            out,
            "seen={} written={written} omitted={} unplaced={} unavailable={}",
            self.seen,
            self.seen - written,
            self.unplaced,
            self.unavailable
        )
        .ok()?;
        Some(out)
    }
}

struct Line<'a>(&'a mut String);

impl Write for Line<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.len() > SCRATCH - self.0.len() {
            return Err(fmt::Error);
        }
        self.0.push_str(s);
        Ok(())
    }
}

struct Geometry(Option<Rect>);

impl fmt::Display for Geometry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(rect) = self.0.filter(Rect::is_finite) else {
            return f.write_str("-");
        };
        let [x, y, right, bottom] =
            [rect.min.x, rect.min.y, rect.max.x, rect.max.y].map(|v| if v == 0. { 0. } else { v });
        write!(f, "[{x:.3},{y:.3},{right:.3},{bottom:.3}]")
    }
}
