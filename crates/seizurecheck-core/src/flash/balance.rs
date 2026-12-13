//! Balanced transitions: how many of the transitions of a flash area lie
//! where about as many pixels turned brighter as darker in the same frame.
//!
//! seizurecheck counts the transitions of every pixel, so an edge that moves
//! across pixels counts like a flash, see
//! `docs/adr/0140-motion-stays-in-the-flash-count.md`. A flash of an area
//! turns its pixels one way at a time. Motion turns some brighter and others
//! next to them darker, and so do areas that flash in opposite directions,
//! lights that are lit in turn and noise. The
//! numbers here say how much of a luminance flash failure is of that second
//! kind. A report states them. They change no verdict, failure, area or
//! count, see
//! `docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md`.

use super::counting::WithRuns;
use super::detection::Direction;
use super::history::History;
use crate::bands::Bands;
use crate::flash::clock::FrameNumber;
use crate::rule_set::BalanceLimit;
use crate::viewing_condition::ViewingCondition;

/// The side of a box in pixels of a 1920 by 1080 frame, the box the two
/// readings that were to take motion out of the count compared rising with
/// falling transitions in, see `docs/adr/0140-motion-stays-in-the-flash-count.md`
/// and `docs/adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md`.
/// Changing it changes every share that ADR 0158 lists.
const BOX_SIDE_AT_1920_BY_1080: u32 = 128;

/// A box balances when its rising and falling transitions differ by a
/// quarter of their number or less, the balance limit of the same two
/// readings.
const BALANCE: BalanceLimit = BalanceLimit::share(1, 4);

/// The share of a failure's transitions that must be balanced for the
/// failure to name the interpretation that motion counts as flashing: one
/// eighth. It lies in the gap that ADR 0158 measured between flashes on a
/// picture that does not move and every failure on a moving picture, and it
/// is low on purpose: a note on a flash in a moving picture is true and
/// changes nothing, while no note on a pan is the miss that matters.
/// Changing it changes which failures name the interpretation, and no
/// verdict.
const NAMED_FROM: Share = Share {
    numerator: 1,
    denominator: 8,
};

/// A share of whole numbers, `numerator / denominator`.
#[derive(Clone, Copy, Debug)]
struct Share {
    numerator: u64,
    denominator: u64,
}

/// How many of a failure's transitions are balanced.
///
/// At each frame of the failure, the transitions counted are those of the
/// pixels of its flash area: the pixels with more runs within one second than
/// the flash limit allows, on the whole frame, that have an admitted
/// transition at that frame. The frame is cut into boxes on a fixed grid from
/// its top left corner, 128 pixels a side at 1920 by 1080 and scaled with the
/// frame. A box balances when the rising and the falling ones among these
/// transitions differ by a quarter of their number or less, and the
/// transitions of such a box are balanced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BalancedTransitions {
    /// The transitions of the pixels of the flash area, added up over the
    /// frames of the failure. At least the pixels of one box.
    pub transitions: u64,
    /// Those of them in boxes that balance.
    pub balanced: u64,
    /// Those of them whose change a shift of the frame before explains, over
    /// content that does not repeat within five steps along the shift. This
    /// is the sixth attempt of issue 37, measured without deciding anything.
    pub motion: u64,
}

impl BalancedTransitions {
    /// Whether at least an eighth of the transitions are balanced. A failure
    /// then names the interpretation that motion counts as flashing. An
    /// eighth is no line between motion and flashing: flashes in a moving
    /// picture lie above it too (ADR 0158).
    #[must_use]
    pub fn name_the_interpretation(self) -> bool {
        // In 128 bits no product can overflow.
        u128::from(self.balanced) * u128::from(NAMED_FROM.denominator)
            >= u128::from(self.transitions) * u128::from(NAMED_FROM.numerator)
    }

    /// The transitions of both, for two frames of one failure.
    fn plus(self, other: Self) -> Self {
        Self {
            transitions: self.transitions + other.transitions,
            balanced: self.balanced + other.balanced,
            motion: self.motion + other.motion,
        }
    }

    /// The transitions of a failure made one frame longer, where either the
    /// frames so far or the new frame can be without one.
    pub(crate) fn sum(so_far: Option<Self>, newest: Option<Self>) -> Option<Self> {
        match (so_far, newest) {
            (Some(so_far), Some(newest)) => Some(so_far.plus(newest)),
            (so_far, newest) => so_far.or(newest),
        }
    }
}

/// The rising and the falling transitions of one box, at the places
/// [`Direction::index`] gives.
type OfBox = [u32; 2];

/// The boxes of frames of one size.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Boxes {
    /// The width of the frames, in pixels.
    width: usize,
    /// The side of a box, in pixels.
    side: usize,
    /// The boxes side by side in a frame, the last of them cut off by the
    /// frame's edge where the width is no multiple of the side.
    columns: usize,
    /// The rows of boxes in a frame, the last cut off the same way.
    rows: usize,
}

impl Boxes {
    /// The boxes of frames of `width` by `height` pixels.
    pub(crate) fn new(width: u32, height: u32) -> Self {
        // A box scales with the frame like a window of the default viewing
        // condition and is rounded down the same way, see
        // docs/adr/0049-flash-area-windows-scale-with-the-frame.md. It is no
        // part of the viewer's vision, so a stated screen does not change it.
        let side = ViewingCondition::default_window(
            BOX_SIDE_AT_1920_BY_1080,
            BOX_SIDE_AT_1920_BY_1080,
            width,
            height,
        )
        .width;
        let in_pixels = |number: u32| usize::try_from(number).expect("a frame fits in usize");
        let (width, height, side) = (in_pixels(width), in_pixels(height), in_pixels(side));
        Self {
            width,
            side,
            columns: width.div_ceil(side),
            rows: height.div_ceil(side),
        }
    }

    /// The balanced transitions of a failure whose frames added up to
    /// `summed`, or `None` when they hold fewer transitions than the pixels
    /// of one box. A share says
    /// how the transitions lie in boxes, and of fewer transitions than a box
    /// holds it says nothing: 3 balanced of 4 would name the interpretation
    /// on four pixels.
    pub(crate) fn at_least_a_box(
        self,
        summed: Option<BalancedTransitions>,
    ) -> Option<BalancedTransitions> {
        let pixels_of_a_box = u64::try_from(self.side * self.side).expect("a box fits in u64");
        summed.filter(|summed| summed.transitions >= pixels_of_a_box)
    }

    /// How many of the transitions of one frame are balanced: `transitions`
    /// holds the admitted transitions of the frame and `over` says which
    /// pixels are in the flash area. `None` when no pixel of the flash area
    /// has a transition.
    #[expect(
        clippy::too_many_arguments,
        reason = "the frame's flash area, transitions, luminance history and the shift tolerance are one measurement"
    )]
    pub(crate) fn measure(
        self,
        over: WithRuns<'_>,
        transitions: &[Option<Direction>],
        bands: &Bands,
        luminance: &History<u32>,
        number: FrameNumber,
        residual: u32,
    ) -> Option<BalancedTransitions> {
        assert_eq!(
            bands.width(),
            self.width,
            "bands of frames as wide as the boxes"
        );
        let jobs = over
            .bands(bands)
            .zip(bands.of(transitions))
            .enumerate()
            .collect();
        let previous = luminance.since(number.saturating_sub(1)).next();
        let of_bands = bands.run(jobs, |(band, (over, transitions))| {
            self.count(
                Bands::first_row(band),
                over,
                transitions,
                luminance.now(),
                previous,
                residual,
            )
        });
        // A box can lie in several bands, so the boxes of all bands are added
        // up before any is held against the limit. Counts add up the same
        // way in any order; the bands are combined in theirs.
        let mut boxes = vec![OfBox::default(); self.columns * self.rows];
        let mut motion = 0;
        for (first_box, of_band, of_band_motion) in of_bands {
            for (of_box, of_band) in boxes[first_box..].iter_mut().zip(of_band) {
                of_box[0] += of_band[0];
                of_box[1] += of_band[1];
            }
            motion += of_band_motion;
        }
        let mut found = BalancedTransitions {
            transitions: 0,
            balanced: 0,
            motion,
        };
        for [rising, falling] in boxes {
            let of_box = u64::from(rising) + u64::from(falling);
            found.transitions += of_box;
            if BALANCE.is_balanced(rising, falling) {
                found.balanced += of_box;
            }
        }
        (found.transitions > 0).then_some(found)
    }

    /// The transitions of the flash area in each box that the rows of one
    /// band reach into, with the place of the first of these boxes among
    /// the boxes of the frame in row order. The band starts at row
    /// `first_row` of the frame.
    fn count(
        self,
        first_row: usize,
        over: WithRuns<'_>,
        transitions: &[Option<Direction>],
        current: &[u32],
        previous: Option<&[u32]>,
        residual: u32,
    ) -> (usize, Vec<OfBox>, u64) {
        let first_box_row = first_row / self.side;
        let rows = transitions.len() / self.width;
        let box_rows = (first_row + rows).div_ceil(self.side) - first_box_row;
        let mut boxes = vec![OfBox::default(); self.columns * box_rows];
        let rows = over
            .every(self.width)
            .zip(transitions.chunks_exact(self.width));
        for (row, (over, transitions)) in rows.enumerate() {
            let box_row = (first_row + row) / self.side - first_box_row;
            let of_row = &mut boxes[box_row * self.columns..][..self.columns];
            let parts = over.every(self.side).zip(transitions.chunks(self.side));
            for (of_box, (over, transitions)) in of_row.iter_mut().zip(parts) {
                for (pixel, transition) in transitions.iter().enumerate() {
                    // Most pixels of most frames have no transition, and
                    // only the others read their run.
                    if let Some(direction) = transition
                        && over.has(pixel)
                    {
                        of_box[direction.index()] += 1;
                    }
                }
            }
        }
        let motion = previous.map_or(0, |previous| {
            self.motion(
                first_row,
                transitions.len() / self.width,
                over,
                transitions,
                current,
                previous,
                residual,
            )
        });
        (first_box_row * self.columns, boxes, motion)
    }

    /// How many transitions of the flash area in this band a shift of the
    /// frame before explains, over content that does not repeat within five
    /// steps along the shift.
    ///
    /// Each tile of the band is matched against the frame before at a small
    /// set of shifts. The best shift must leave a mean difference within
    /// `residual`. The tile repeats when the picture five steps or fewer
    /// along or against the shift matches it within the same difference, and
    /// a repeating tile explains nothing. This is the sixth attempt of issue
    /// 37 without its vetoes; it informs a reader and decides no verdict.
    #[expect(
        clippy::too_many_arguments,
        reason = "one band's picture, its flash area, transitions and the shift tolerance"
    )]
    fn motion(
        self,
        first_row: usize,
        rows: usize,
        over: WithRuns<'_>,
        transitions: &[Option<Direction>],
        current: &[u32],
        previous: &[u32],
        residual: u32,
    ) -> u64 {
        let width = self.width;
        let over_rows: Vec<WithRuns<'_>> = over.every(width).collect();
        let tile = (self.side / 4).max(4);
        let step = (tile / 2).max(1);
        let shifts: Vec<(isize, isize)> = {
            let s = isize::try_from(step).expect("a shift fits");
            let mut shifts = vec![
                (s, 0),
                (-s, 0),
                (0, s),
                (0, -s),
                (2 * s, 0),
                (-2 * s, 0),
                (0, 2 * s),
                (0, -2 * s),
                (s, s),
                (-s, s),
                (s, -s),
                (-s, -s),
            ];
            shifts.dedup();
            shifts
        };
        let mut explained = 0;
        for x0 in (0..width).step_by(tile) {
            let x1 = (x0 + tile).min(width);
            let mut best: Option<((isize, isize), u64)> = None;
            for &(dx, dy) in &shifts {
                let (mut sum, mut count) = (0u64, 0u64);
                for row in 0..rows {
                    let y = first_row + row;
                    let Some(other) = y.checked_add_signed(dy) else {
                        continue;
                    };
                    if other >= current.len() / width {
                        continue;
                    }
                    for x in x0..x1 {
                        let Some(other_x) = x.checked_add_signed(dx) else {
                            continue;
                        };
                        if other_x >= width {
                            continue;
                        }
                        let (here, there) = (y * width + x, other * width + other_x);
                        if here >= current.len() || there >= previous.len() {
                            continue;
                        }
                        sum += u64::from(current[here].abs_diff(previous[there]));
                        count += 1;
                    }
                }
                if count < u64::try_from((x1 - x0) * rows / 2).unwrap_or(0) {
                    continue;
                }
                let mean = sum / count.max(1);
                if best.is_none_or(|(_, best_mean)| mean < best_mean) {
                    best = Some(((dx, dy), mean));
                }
            }
            let Some(((dx, dy), mean)) = best else {
                continue;
            };
            if mean > u64::from(residual) {
                continue;
            }
            let sample = |ox: isize, oy: isize| {
                let (mut sum, mut count) = (0u64, 0u64);
                for row in (0..rows).step_by(4) {
                    let y = first_row + row;
                    let Some(other) = y.checked_add_signed(oy) else {
                        continue;
                    };
                    if other >= current.len() / width {
                        continue;
                    }
                    for x in (x0..x1).step_by(4) {
                        let Some(other_x) = x.checked_add_signed(ox) else {
                            continue;
                        };
                        if other_x >= width {
                            continue;
                        }
                        let (here, there) = (y * width + x, other * width + other_x);
                        if here >= current.len() || there >= current.len() {
                            continue;
                        }
                        sum += u64::from(current[here].abs_diff(current[there]));
                        count += 1;
                    }
                }
                (count >= 4).then(|| sum / count.max(1))
            };
            let repeats = (1..=5isize).any(|k| {
                [sample(dx * k, dy * k), sample(-dx * k, -dy * k)]
                    .into_iter()
                    .flatten()
                    .any(|mean| mean <= u64::from(residual))
            });
            if repeats {
                continue;
            }
            for row in 0..rows {
                let y = first_row + row;
                let Some(other) = y.checked_add_signed(dy) else {
                    continue;
                };
                for x in x0..x1 {
                    let Some(other_x) = x.checked_add_signed(dx) else {
                        continue;
                    };
                    let here = y * width + x;
                    let there = other * width + other_x;
                    if transitions[row * width + x].is_none() || !over_rows[row].has(x) {
                        continue;
                    }
                    if here < current.len()
                        && there < previous.len()
                        && u64::from(current[here].abs_diff(previous[there])) <= u64::from(residual)
                    {
                        explained += 1;
                    }
                }
            }
        }
        explained
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_128_pixels_at_1920_by_1080_and_follows_the_larger_scale() {
        let side = |width, height| Boxes::new(width, height).side;
        assert_eq!(side(1920, 1080), 128);
        assert_eq!(side(3840, 2160), 256);
        assert_eq!(side(1280, 720), 85);
        // 480 / 1920 is a quarter and 480 / 1080 is 0.444: 128 x 0.444 = 56.9.
        assert_eq!(side(480, 480), 56);
        assert_eq!(side(8, 8), 1);
    }

    #[test]
    fn the_last_boxes_are_cut_off_by_the_edge_of_the_frame() {
        let boxes = Boxes::new(1920, 1080);
        assert_eq!((boxes.columns, boxes.rows), (15, 9));
    }

    #[test]
    fn an_eighth_of_the_transitions_names_the_interpretation() {
        let of = |transitions, balanced| {
            BalancedTransitions {
                transitions,
                balanced,
                motion: 0,
            }
            .name_the_interpretation()
        };
        assert!(of(8, 1));
        assert!(of(800, 100));
        assert!(!of(801, 100));
        assert!(of(2, 1));
        assert!(!of(9, 1));
        assert!(!of(1, 0));
        assert!(of(u64::MAX, u64::MAX));
        // u64::MAX is 8 x (u64::MAX / 8) + 7.
        assert!(of(u64::MAX, u64::MAX / 8 + 1));
        assert!(!of(u64::MAX, u64::MAX / 8));
    }

    #[test]
    fn a_failure_with_fewer_transitions_than_a_box_holds_has_no_sign() {
        let boxes = Boxes::new(1920, 1080);
        let of = |transitions| {
            Some(BalancedTransitions {
                transitions,
                balanced: transitions,
                motion: 0,
            })
        };
        assert_eq!(boxes.at_least_a_box(of(128 * 128)), of(128 * 128));
        assert_eq!(boxes.at_least_a_box(of(128 * 128 - 1)), None);
        assert_eq!(boxes.at_least_a_box(None), None);
        // At 1280 by 720 a box is 85 pixels a side.
        let boxes = Boxes::new(1280, 720);
        assert_eq!(boxes.at_least_a_box(of(85 * 85)), of(85 * 85));
        assert_eq!(boxes.at_least_a_box(of(85 * 85 - 1)), None);
    }

    #[test]
    fn frames_without_a_transition_add_nothing() {
        let some = BalancedTransitions {
            transitions: 5,
            balanced: 2,
            motion: 1,
        };
        assert_eq!(BalancedTransitions::sum(None, None), None);
        assert_eq!(BalancedTransitions::sum(Some(some), None), Some(some));
        assert_eq!(BalancedTransitions::sum(None, Some(some)), Some(some));
        assert_eq!(
            BalancedTransitions::sum(Some(some), Some(some)),
            Some(BalancedTransitions {
                transitions: 10,
                balanced: 4,
                motion: 2,
            })
        );
    }
}
