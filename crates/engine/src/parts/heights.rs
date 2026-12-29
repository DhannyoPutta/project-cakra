//! Where the ground of a map is higher than a line, from the heights on a grid. It only calculates.

use std::collections::BTreeMap;

/// Heights at each place from left to right and up, row by row from the lowest on. Where nothing is
/// known, there is a hole in the map.
pub(super) struct Grid {
    pub across: Vec<f64>,
    pub up: Vec<f64>,
    pub values: Vec<Option<f64>>,
}

type Points = Vec<(f64, f64)>;

/// The edges of some ground, and the parts of them that are not an edge of the map.
pub(super) struct Ground {
    pub edges: Vec<Points>,
    pub lines: Vec<Points>,
}

/// A corner of the ground: a place of the grid, or somewhere on the way to the next one to the
/// right or up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Corner {
    At(usize),
    Right(usize),
    Up(usize),
}

impl Ground {
    pub fn corners(&self) -> usize {
        self.edges.iter().chain(&self.lines).map(Vec::len).sum()
    }
}

impl Grid {
    /// All that is known, however high.
    pub fn whole(&self) -> Vec<Points> {
        self.higher(f64::NEG_INFINITY).edges
    }

    /// All that is higher than this.
    ///
    /// Each cell of the grid adds the edges of its own part, always with the ground on the left. An
    /// edge between two cells is then there twice, once in each direction, and goes away. What is
    /// left is put together to rings.
    pub fn higher(&self, level: f64) -> Ground {
        let mut next: BTreeMap<Corner, Vec<(Corner, bool)>> = BTreeMap::new();
        let wide = self.across.len();
        for first in 0..self.values.len().saturating_sub(wide) {
            if first % wide + 1 == wide {
                continue;
            }
            // Against the clock, from the lower left one.
            let at = [first, first + 1, first + wide + 1, first + wide];
            let [Some(a), Some(b), Some(c), Some(d)] = at.map(|at| self.values[at]) else {
                continue;
            };
            let sides = [
                Corner::Right(at[0]),
                Corner::Up(at[1]),
                Corner::Right(at[3]),
                Corner::Up(at[0]),
            ];
            for part in parts([a, b, c, d], level, at.map(Corner::At), sides) {
                for (i, corner) in part.iter().enumerate() {
                    let to = part[(i + 1) % part.len()];
                    let is_line = !matches!((corner, to), (Corner::At(_), _) | (_, Corner::At(_)));
                    let back = next.get_mut(&to).and_then(|all| {
                        let own = all.iter().position(|(other, _)| other == corner)?;
                        // Two lines cannot be the same one, only two edges of cells.
                        (!is_line).then(|| all.remove(own))
                    });
                    if back.is_none() {
                        next.entry(*corner).or_default().push((to, is_line));
                    }
                }
            }
        }
        let mut ground = Ground {
            edges: Vec::new(),
            lines: Vec::new(),
        };
        let starts: Vec<Corner> = next.keys().copied().collect();
        for start in starts {
            // Two rings can meet in a corner.
            loop {
                let mut ring = Vec::new();
                let mut at = start;
                while let Some((to, is_line)) = next.get_mut(&at).and_then(Vec::pop) {
                    ring.push((at, is_line));
                    at = to;
                    if at == start {
                        break;
                    }
                }
                if ring.is_empty() {
                    break;
                }
                self.add(&mut ground, &ring, level);
            }
        }
        ground
    }

    /// A ring, and the lines in it. Each corner says whether a line goes on from it.
    fn add(&self, ground: &mut Ground, ring: &[(Corner, bool)], level: f64) {
        let points: Points = ring
            .iter()
            .map(|(corner, _)| self.place(*corner, level))
            .collect();
        match ring.iter().position(|(_, is_line)| !is_line) {
            None => {
                let mut whole = points.clone();
                whole.push(points[0]);
                ground.lines.push(whole);
            }
            Some(first) => {
                let mut line = Vec::new();
                // Begins behind an edge of the map, so that no line is cut in two.
                for i in (0..ring.len()).map(|i| (first + 1 + i) % ring.len()) {
                    line.push(points[i]);
                    if !ring[i].1 {
                        if line.len() > 1 {
                            ground.lines.push(line);
                        }
                        line = Vec::new();
                    }
                }
            }
        }
        ground.edges.push(points);
    }

    fn place(&self, corner: Corner, level: f64) -> (f64, f64) {
        let wide = self.across.len();
        let of = |at: usize| (self.across[at % wide], self.up[at / wide]);
        let (from, to) = match corner {
            Corner::At(at) => return of(at),
            Corner::Right(at) => (at, at + 1),
            Corner::Up(at) => (at, at + wide),
        };
        let height = |at: usize| self.values[at].unwrap_or(level);
        let (low, high) = (height(from), height(to));
        // Halves, because the whole way can be more than a number can be.
        let share = (level / 2.0 - low / 2.0) / (high / 2.0 - low / 2.0);
        let (one, other) = (of(from), of(to));
        let on = |one: f64, other: f64| one + (other - one) * share.clamp(0.0, 1.0);
        (on(one.0, other.0), on(one.1, other.1))
    }
}

/// The parts of one cell that are higher, by their corners. `sides[i]` is between the corners `i`
/// and `i + 1`.
fn parts(
    heights: [f64; 4],
    level: f64,
    corners: [Corner; 4],
    sides: [Corner; 4],
) -> Vec<Vec<Corner>> {
    let is_high = heights.map(|height| height > level);
    let middle = heights.iter().map(|height| height / 4.0).sum::<f64>();
    if is_high[0] == is_high[2] && is_high[1] == is_high[3] && is_high[0] != is_high[1] {
        // Two hills meet here. If the middle is not higher, they do not touch each other.
        if middle <= level {
            let own = (0..4).filter(|i| is_high[*i]);
            return own
                .map(|i| vec![sides[(i + 3) % 4], corners[i], sides[i]])
                .collect();
        }
    }
    let mut part = Vec::new();
    for i in 0..4 {
        if is_high[i] {
            part.push(corners[i]);
        }
        if is_high[i] != is_high[(i + 1) % 4] {
            part.push(sides[i]);
        }
    }
    match part.is_empty() {
        true => Vec::new(),
        false => vec![part],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(across: usize, values: &[f64]) -> Grid {
        Grid {
            across: (0..across).map(|i| i as f64).collect(),
            up: (0..values.len() / across).map(|i| i as f64).collect(),
            values: values
                .iter()
                .map(|one| (!one.is_nan()).then_some(*one))
                .collect(),
        }
    }

    /// Twice the area, below 0 for a hole.
    fn area(ring: &[(f64, f64)]) -> f64 {
        let next = ring.iter().cycle().skip(1);
        let each = ring.iter().zip(next).map(|(a, b)| a.0 * b.1 - b.0 * a.1);
        each.sum()
    }

    #[test]
    fn one_hill_has_one_ring() {
        let hill = grid(3, &[0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0]).higher(1.0);
        assert_eq!((hill.edges.len(), hill.lines.len()), (1, 1));
        assert_eq!(hill.lines[0].first(), hill.lines[0].last());
        // A square on its corner, half a step from the middle to each side.
        assert_eq!(area(&hill.edges[0]), 1.0);
    }

    #[test]
    fn a_valley_is_a_hole() {
        let valley = grid(3, &[2.0, 2.0, 2.0, 2.0, 0.0, 2.0, 2.0, 2.0, 2.0]).higher(1.0);
        let mut areas: Vec<f64> = valley.edges.iter().map(|ring| area(ring)).collect();
        areas.sort_by(f64::total_cmp);
        assert_eq!(areas, [-1.0, 8.0]);
        // The edge of the map is no line of the same height.
        assert_eq!(valley.lines.len(), 1);
    }

    #[test]
    fn two_hills_in_one_cell_touch_if_the_middle_is_higher() {
        assert_eq!(grid(2, &[4.0, 0.0, 0.0, 4.0]).higher(1.0).edges.len(), 1);
        let apart = grid(2, &[4.0, 0.0, 0.0, 4.0]).higher(3.0);
        assert_eq!((apart.edges.len(), apart.lines.len()), (2, 2));
        assert_eq!(apart.lines[0].len(), 2);
    }

    #[test]
    fn where_nothing_is_known_there_is_a_hole_in_the_map() {
        let mut values = [1.0; 16];
        values[5] = f64::NAN;
        // Of the nine cells, four have this corner.
        let whole = grid(4, &values).whole();
        let all: f64 = whole.iter().map(|ring| area(ring)).sum();
        assert_eq!(all, 10.0);
        let none = grid(2, &[1.0, 1.0, 1.0, f64::NAN]);
        assert!(none.whole().is_empty() && none.higher(0.0).lines.is_empty());
    }

    #[test]
    fn heights_that_are_exactly_a_line_break_nothing() {
        for level in [0.0, 1.0, 2.0] {
            let steps = grid(
                4,
                &[0.0, 1.0, 2.0, 1.0, 1.0, 1.0, 1.0, 0.0, 2.0, 1.0, 0.0, 1.0],
            );
            let ground = steps.higher(level);
            let all: f64 = ground.edges.iter().map(|ring| area(ring)).sum();
            assert!((0.0..=12.0).contains(&all), "{level} {all}");
            let ends = ground.edges.iter().chain(&ground.lines).flatten();
            assert!(ends.copied().all(|(x, y)| x.is_finite() && y.is_finite()));
        }
    }
}
