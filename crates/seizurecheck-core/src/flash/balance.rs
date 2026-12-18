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

/// A whole-pixel shift `(dx, dy)` mapping `previous` onto `current`:
/// `current(x, y)` is compared with `previous(x + dx, y + dy)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shift {
    dx: isize,
    dy: isize,
}

/// One rectangular tile `[x0..x1) x [y0..y1)` of pixels in a frame.
#[derive(Clone, Copy, Debug)]
struct Tile {
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
}

/// The three consecutive luminance planes (`N`, `N - 1`, `N - 2`) and residual
/// tolerance needed to measure how many transitions of a failing frame look
/// like motion over non-repeating content.
#[derive(Clone, Copy)]
pub(crate) struct MotionContext<'a> {
    pub(crate) current: &'a [u32],
    pub(crate) previous: &'a [u32],
    pub(crate) before_previous: &'a [u32],
    pub(crate) residual: u32,
}

/// A quarter of the critical luminance difference, in photometry units
/// (`1 / 65,536 cd/m2`), floored at `1`.
pub(crate) fn motion_residual(least_change_cd_m2: u32) -> u32 {
    let units =
        u64::from(least_change_cd_m2) * u64::from(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
    u32::try_from((units / 4).max(1)).unwrap_or(u32::MAX)
}

/// Builds a [`MotionContext`] for `number` from `luminance` when frames
/// `number`, `number - 1`, and `number - 2` are all retained.
pub(crate) fn motion_context_from_history(
    luminance: &History<u32>,
    number: FrameNumber,
    residual: u32,
) -> Option<MotionContext<'_>> {
    let prev_num = number.checked_sub(1)?;
    let before_num = number.checked_sub(2)?;
    let current = luminance.frame_slice(number)?;
    let previous = luminance.frame_slice(prev_num)?;
    let before_previous = luminance.frame_slice(before_num)?;
    Some(MotionContext {
        current,
        previous,
        before_previous,
        residual,
    })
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
    /// The height of the frames, in pixels.
    height: usize,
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
            height,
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

    pub(crate) fn side(self) -> usize {
        self.side
    }

    pub(crate) fn columns(self) -> usize {
        self.columns
    }

    pub(crate) fn rows(self) -> usize {
        self.rows
    }

    #[expect(
        clippy::unused_self,
        reason = "method on Boxes matching the measure API"
    )]
    pub(crate) fn finalize(self, boxes: &[[u32; 2]]) -> Option<BalancedTransitions> {
        let mut found = BalancedTransitions {
            transitions: 0,
            balanced: 0,
            motion: 0,
        };
        for &[rising, falling] in boxes {
            let of_box = u64::from(rising) + u64::from(falling);
            found.transitions += of_box;
            if BALANCE.is_balanced(rising, falling) {
                found.balanced += of_box;
            }
        }
        (found.transitions > 0).then_some(found)
    }

    /// Side of a block-matching tile in pixels: a quarter of a box, floored at 16
    /// so small frames still hold enough structure per tile to reject false matches.
    fn tile_side(self) -> usize {
        (self.side / 4).max(16)
    }

    /// Maximum whole-pixel displacement searched in each axis.
    fn motion_reach(self) -> isize {
        isize::try_from((self.side / 8).max(8)).expect("motion reach fits in isize")
    }

    /// How many of the transitions of one frame are balanced: `transitions`
    /// holds the admitted transitions of the frame and `over` says which
    /// pixels are in the flash area. `None` when no pixel of the flash area
    /// has a transition.
    pub(crate) fn measure(
        self,
        over: WithRuns<'_>,
        transitions: &[Option<Direction>],
        bands: &Bands,
        motion: Option<MotionContext<'_>>,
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
        let of_bands = bands.run(jobs, |(band, (over, transitions))| {
            self.count(Bands::first_row(band), over, transitions)
        });
        // A box can lie in several bands, so the boxes of all bands are added
        // up before any is held against the limit. Counts add up the same
        // way in any order; the bands are combined in theirs.
        let mut boxes = vec![OfBox::default(); self.columns * self.rows];
        for (first_box, of_band) in of_bands {
            for (of_box, of_band) in boxes[first_box..].iter_mut().zip(of_band) {
                of_box[0] += of_band[0];
                of_box[1] += of_band[1];
            }
        }
        let mut found = self.finalize(&boxes)?;
        if let Some(motion) = motion {
            found.motion = self.measure_motion_dense(over, transitions, motion, bands);
        }
        Some(found)
    }

    /// Like [`Self::measure`], reading compact 2-bit per-band transition bitsets directly
    /// so callers never need to unpack a dense `Option<Direction>` plane.
    pub(crate) fn measure_packed(
        self,
        over: WithRuns<'_>,
        packed: &[Option<super::admission::PackedBandBits>],
        filtered: Option<&[Option<super::admission::PackedBandBits>]>,
        bands: &Bands,
        motion: Option<MotionContext<'_>>,
    ) -> Option<BalancedTransitions> {
        assert_eq!(
            bands.width(),
            self.width,
            "bands of frames as wide as the boxes"
        );
        let words_per_row = self.width.div_ceil(64);
        let aligned = self.width.is_multiple_of(64) && self.side.is_multiple_of(64);
        let jobs: Vec<_> = over.bands(bands).enumerate().collect();
        let of_bands = bands.run(jobs, |(band, over)| {
            let first_row = Bands::first_row(band);
            let first_box_row = first_row / self.side;
            let src = filtered
                .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                .or_else(|| packed.get(band).and_then(Option::as_ref));
            let Some((rise_b, fall_b)) = src else {
                return (first_box_row * self.columns, Vec::new());
            };
            if over.band_inactive() {
                return (first_box_row * self.columns, Vec::new());
            }
            let rows = rise_b.len() / words_per_row;
            let box_rows = (first_row + rows).div_ceil(self.side) - first_box_row;
            let mut boxes = vec![OfBox::default(); self.columns * box_rows];
            if aligned {
                let blocks_per_row = self.width / 64;
                let blocks_per_box = self.side / 64;
                for row in 0..rows {
                    let box_row = (first_row + row) / self.side - first_box_row;
                    let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                    let w_base = row * words_per_row;
                    let row_block_base = row * blocks_per_row;
                    for bx in 0..blocks_per_row {
                        let r_mask = rise_b[w_base + bx];
                        let f_mask = fall_b[w_base + bx];
                        if (r_mask | f_mask) == 0 {
                            continue;
                        }
                        let active = over.block_active_mask_64(row_block_base + bx);
                        if active == 0 {
                            continue;
                        }
                        let of_box = &mut of_row[bx / blocks_per_box];
                        of_box[0] += (r_mask & active).count_ones();
                        of_box[1] += (f_mask & active).count_ones();
                    }
                }
            } else {
                for row in 0..rows {
                    let box_row = (first_row + row) / self.side - first_box_row;
                    let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                    let w_base = row * words_per_row;
                    let p_base = row * self.width;
                    for wi in 0..words_per_row {
                        let mut rb = rise_b[w_base + wi];
                        while rb != 0 {
                            let b = rb.trailing_zeros() as usize;
                            rb &= rb - 1;
                            let col = (wi << 6) + b;
                            if col < self.width && over.has(p_base + col) {
                                of_row[col / self.side][0] += 1;
                            }
                        }
                        let mut fb = fall_b[w_base + wi];
                        while fb != 0 {
                            let b = fb.trailing_zeros() as usize;
                            fb &= fb - 1;
                            let col = (wi << 6) + b;
                            if col < self.width && over.has(p_base + col) {
                                of_row[col / self.side][1] += 1;
                            }
                        }
                    }
                }
            }
            (first_box_row * self.columns, boxes)
        });
        let mut boxes = vec![OfBox::default(); self.columns * self.rows];
        for (first_box, of_band) in of_bands {
            for (of_box, of_band) in boxes[first_box..].iter_mut().zip(of_band) {
                of_box[0] += of_band[0];
                of_box[1] += of_band[1];
            }
        }
        let mut found = self.finalize(&boxes)?;
        if let Some(motion) = motion {
            found.motion = self.measure_motion_packed(over, packed, filtered, motion, bands);
        }
        Some(found)
    }

    /// Like [`Self::measure_packed`], evaluating active pixels at historical frame
    /// `target_frame <= now` directly from `counter`'s 41-frame `(heads, spill)` arrays.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "box geometry, historical counter snapshot, packed bitsets, and thread pool"
    )]
    pub(crate) fn measure_packed_at_frame(
        self,
        counter: &super::counting::Counter,
        parent: Option<(&super::counting::Counter, &[Vec<u64>])>,
        place: usize,
        target_frame: super::clock::FrameNumber,
        target_wf: super::clock::FrameNumber,
        packed: &[Option<super::admission::PackedBandBits>],
        filtered: Option<&[Option<super::admission::PackedBandBits>]>,
        bands: &Bands,
    ) -> Option<BalancedTransitions> {
        let words_per_row = self.width.div_ceil(64);
        let aligned = self.width.is_multiple_of(64) && self.side.is_multiple_of(64);
        let num_bands = packed.len();
        let jobs: Vec<usize> = (0..num_bands).collect();
        let of_bands = bands.run(jobs, |band| {
            let first_row = Bands::first_row(band);
            let first_box_row = first_row / self.side;
            let src = filtered
                .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                .or_else(|| packed.get(band).and_then(Option::as_ref));
            let Some((rise_b, fall_b)) = src else {
                return (first_box_row * self.columns, Vec::new());
            };
            let self_ok = counter.band_newest_at(band, place) >= target_wf;
            let parent_ok = parent.is_some_and(|(p, _)| p.band_newest_at(band, place) >= target_wf);
            if !self_ok && !parent_ok {
                return (first_box_row * self.columns, Vec::new());
            }
            let rows = rise_b.len() / words_per_row;
            let box_rows = (first_row + rows).div_ceil(self.side) - first_box_row;
            let mut boxes = vec![OfBox::default(); self.columns * box_rows];
            let delta_plans = counter.build_band_delta_plans(parent, band, target_frame, target_wf);
            if aligned {
                let blocks_per_row = self.width / 64;
                let blocks_per_box = self.side / 64;
                for row in 0..rows {
                    let box_row = (first_row + row) / self.side - first_box_row;
                    let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                    let w_base = row * words_per_row;
                    let row_block_base = row * blocks_per_row;
                    for bx in 0..blocks_per_row {
                        let r_mask = rise_b[w_base + bx];
                        let f_mask = fall_b[w_base + bx];
                        let cand = r_mask | f_mask;
                        if cand == 0 {
                            continue;
                        }
                        let active = counter.block_active_mask_at_frame_64_with_plan(
                            parent,
                            band,
                            row_block_base + bx,
                            place,
                            target_frame,
                            target_wf,
                            cand,
                            &delta_plans,
                        );
                        if active == 0 {
                            continue;
                        }
                        let of_box = &mut of_row[bx / blocks_per_box];
                        of_box[0] += (r_mask & active).count_ones();
                        of_box[1] += (f_mask & active).count_ones();
                    }
                }
            } else if self.width.is_multiple_of(64) {
                let blocks_per_row = self.width / 64;
                for row in 0..rows {
                    let y = first_row + row;
                    let box_row = y / self.side - first_box_row;
                    let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                    let w_base = row * words_per_row;
                    let row_block_base = row * blocks_per_row;
                    for wi in 0..words_per_row {
                        let r_mask = rise_b[w_base + wi];
                        let f_mask = fall_b[w_base + wi];
                        let cand = r_mask | f_mask;
                        if cand == 0 {
                            continue;
                        }
                        let active = counter.block_active_mask_at_frame_64_with_plan(
                            parent,
                            band,
                            row_block_base + wi,
                            place,
                            target_frame,
                            target_wf,
                            cand,
                            &delta_plans,
                        );
                        if active == 0 {
                            continue;
                        }
                        let mut rb = r_mask & active;
                        let base_col = wi << 6;
                        while rb != 0 {
                            let b = rb.trailing_zeros() as usize;
                            rb &= rb - 1;
                            of_row[(base_col + b) / self.side][0] += 1;
                        }
                        let mut fb = f_mask & active;
                        while fb != 0 {
                            let b = fb.trailing_zeros() as usize;
                            fb &= fb - 1;
                            of_row[(base_col + b) / self.side][1] += 1;
                        }
                    }
                }
            } else {
                let has = counter.has_runs_at_frame(
                    place + 1,
                    target_frame,
                    target_wf,
                    super::counting::RunReadings::default(),
                );
                for row in 0..rows {
                    let y = first_row + row;
                    let box_row = y / self.side - first_box_row;
                    let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                    let w_base = row * words_per_row;
                    for wi in 0..words_per_row {
                        let mut rb = rise_b[w_base + wi];
                        while rb != 0 {
                            let b = rb.trailing_zeros() as usize;
                            rb &= rb - 1;
                            let col = (wi << 6) + b;
                            if col < self.width && has(col, y) {
                                of_row[col / self.side][0] += 1;
                            }
                        }
                        let mut fb = fall_b[w_base + wi];
                        while fb != 0 {
                            let b = fb.trailing_zeros() as usize;
                            fb &= fb - 1;
                            let col = (wi << 6) + b;
                            if col < self.width && has(col, y) {
                                of_row[col / self.side][1] += 1;
                            }
                        }
                    }
                }
            }
            (first_box_row * self.columns, boxes)
        });
        let mut boxes = vec![OfBox::default(); self.columns * self.rows];
        for (first_box, of_band) in of_bands {
            for (of_box, of_band) in boxes[first_box..].iter_mut().zip(of_band) {
                of_box[0] += of_band[0];
                of_box[1] += of_band[1];
            }
        }
        self.finalize(&boxes)
    }

    /// Counts how many active transitions at historical frame `target_frame <= now`
    /// look like motion over non-repeating content, running in parallel on `bands`.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "historical counter snapshot, packed transitions, luminance context, and thread pool"
    )]
    pub(crate) fn measure_motion_packed_at_frame(
        self,
        counter: &super::counting::Counter,
        parent: Option<(&super::counting::Counter, &[Vec<u64>])>,
        place: usize,
        target_frame: super::clock::FrameNumber,
        target_wf: super::clock::FrameNumber,
        packed: &[Option<super::admission::PackedBandBits>],
        filtered: Option<&[Option<super::admission::PackedBandBits>]>,
        motion: MotionContext<'_>,
        bands: &Bands,
    ) -> u64 {
        let words_per_row = self.width.div_ceil(64);
        let width_aligned = self.width.is_multiple_of(64);
        let blocks_per_row = self.width / 64;
        let band_rows = crate::bands::BAND_ROWS;
        let num_bands = packed.len();
        let active_bands: Vec<bool> = (0..num_bands)
            .map(|band| {
                let src = filtered
                    .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                    .or_else(|| packed.get(band).and_then(Option::as_ref));
                src.is_some()
                    && (counter.band_newest_at(band, place) >= target_wf
                        || parent.is_some_and(|(p, _)| p.band_newest_at(band, place) >= target_wf))
            })
            .collect();
        let band_plans: Vec<_> = (0..num_bands)
            .map(|band| {
                (width_aligned && active_bands[band])
                    .then(|| counter.build_band_delta_plans(parent, band, target_frame, target_wf))
            })
            .collect();

        self.measure_motion(motion, bands, |tile, active_out| {
            let first_band = tile.y0 / band_rows;
            let last_band = (tile.y1 - 1) / band_rows;
            for (band, delta_plan_opt) in band_plans
                .iter()
                .enumerate()
                .take(last_band + 1)
                .skip(first_band)
            {
                if !active_bands.get(band).copied().unwrap_or(false) {
                    continue;
                }
                let src = filtered
                    .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                    .or_else(|| packed.get(band).and_then(Option::as_ref));
                let Some((rise_b, fall_b)) = src else {
                    continue;
                };
                let band_y0 = Bands::first_row(band);
                let y_start = tile.y0.max(band_y0);
                let y_end = tile.y1.min(band_y0 + rise_b.len() / words_per_row);
                let w0 = tile.x0 / 64;
                let w1 = (tile.x1 - 1) / 64;
                if width_aligned {
                    let delta_plans = delta_plan_opt.as_ref().expect("built for active band");
                    for y in y_start..y_end {
                        let local_row = y - band_y0;
                        let w_base = local_row * words_per_row;
                        let row_block_base = local_row * blocks_per_row;
                        for wi in w0..=w1 {
                            let cand = rise_b[w_base + wi] | fall_b[w_base + wi];
                            if cand == 0 {
                                continue;
                            }
                            let mut active = counter.block_active_mask_at_frame_64_with_plan(
                                parent,
                                band,
                                row_block_base + wi,
                                place,
                                target_frame,
                                target_wf,
                                cand,
                                delta_plans,
                            );
                            let base_col = wi << 6;
                            while active != 0 {
                                let b = active.trailing_zeros() as usize;
                                active &= active - 1;
                                let col = base_col + b;
                                if col >= tile.x0 && col < tile.x1 {
                                    active_out.push((col, y));
                                }
                            }
                        }
                    }
                } else {
                    let has = counter.has_runs_at_frame(
                        place + 1,
                        target_frame,
                        target_wf,
                        super::counting::RunReadings::default(),
                    );
                    for y in y_start..y_end {
                        let local_row = y - band_y0;
                        let w_base = local_row * words_per_row;
                        for wi in w0..=w1 {
                            let mut cand = rise_b[w_base + wi] | fall_b[w_base + wi];
                            let base_col = wi << 6;
                            while cand != 0 {
                                let b = cand.trailing_zeros() as usize;
                                cand &= cand - 1;
                                let col = base_col + b;
                                if col >= tile.x0 && col < tile.x1 && has(col, y) {
                                    active_out.push((col, y));
                                }
                            }
                        }
                    }
                }
            }
        })
    }

    fn measure_motion_dense(
        self,
        over: WithRuns<'_>,
        transitions: &[Option<Direction>],
        motion: MotionContext<'_>,
        bands: &Bands,
    ) -> u64 {
        let over_bands: Vec<WithRuns<'_>> = over.bands(bands).collect();
        let band_rows = crate::bands::BAND_ROWS;
        self.measure_motion(motion, bands, |tile, active_out| {
            let first_band = tile.y0 / band_rows;
            let last_band = (tile.y1 - 1) / band_rows;
            for (band, &over_b) in over_bands
                .iter()
                .enumerate()
                .take(last_band + 1)
                .skip(first_band)
            {
                if over_b.band_inactive() {
                    continue;
                }
                let band_y0 = Bands::first_row(band);
                let y_start = tile.y0.max(band_y0);
                let y_end = tile.y1.min((band_y0 + band_rows).min(self.height));
                for y in y_start..y_end {
                    let local_row = y - band_y0;
                    let p_base = local_row * self.width;
                    let tr_row = &transitions[y * self.width..][..self.width];
                    for (x, tr) in tr_row.iter().enumerate().take(tile.x1).skip(tile.x0) {
                        if tr.is_some() && over_b.has(p_base + x) {
                            active_out.push((x, y));
                        }
                    }
                }
            }
        })
    }

    fn measure_motion_packed(
        self,
        over: WithRuns<'_>,
        packed: &[Option<super::admission::PackedBandBits>],
        filtered: Option<&[Option<super::admission::PackedBandBits>]>,
        motion: MotionContext<'_>,
        bands: &Bands,
    ) -> u64 {
        let over_bands: Vec<WithRuns<'_>> = over.bands(bands).collect();
        let words_per_row = self.width.div_ceil(64);
        let width_aligned = self.width.is_multiple_of(64);
        let blocks_per_row = self.width / 64;
        let band_rows = crate::bands::BAND_ROWS;
        self.measure_motion(motion, bands, |tile, active_out| {
            let first_band = tile.y0 / band_rows;
            let last_band = (tile.y1 - 1) / band_rows;
            for (band, &over_b) in over_bands
                .iter()
                .enumerate()
                .take(last_band + 1)
                .skip(first_band)
            {
                if over_b.band_inactive() {
                    continue;
                }
                let src = filtered
                    .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                    .or_else(|| packed.get(band).and_then(Option::as_ref));
                let Some((rise_b, fall_b)) = src else {
                    continue;
                };
                let band_y0 = Bands::first_row(band);
                let y_start = tile.y0.max(band_y0);
                let y_end = tile.y1.min(band_y0 + rise_b.len() / words_per_row);
                let w0 = tile.x0 / 64;
                let w1 = (tile.x1 - 1) / 64;
                for y in y_start..y_end {
                    let local_row = y - band_y0;
                    let w_base = local_row * words_per_row;
                    let p_base = local_row * self.width;
                    let row_block_base = local_row * blocks_per_row;
                    for wi in w0..=w1 {
                        let cand = rise_b[w_base + wi] | fall_b[w_base + wi];
                        if cand == 0 {
                            continue;
                        }
                        let base_col = wi << 6;
                        if width_aligned {
                            let mut active =
                                cand & over_b.block_active_mask_64(row_block_base + wi);
                            while active != 0 {
                                let b = active.trailing_zeros() as usize;
                                active &= active - 1;
                                let col = base_col + b;
                                if col >= tile.x0 && col < tile.x1 {
                                    active_out.push((col, y));
                                }
                            }
                        } else {
                            let mut bits = cand;
                            while bits != 0 {
                                let b = bits.trailing_zeros() as usize;
                                bits &= bits - 1;
                                let col = base_col + b;
                                if col >= tile.x0 && col < tile.x1 && over_b.has(p_base + col) {
                                    active_out.push((col, y));
                                }
                            }
                        }
                    }
                }
            }
        })
    }

    /// Runs whole-pixel block matching, the backward check against `N - 2`,
    /// and the 5-step repeat test across tile rows in parallel on `bands`.
    fn measure_motion(
        self,
        motion: MotionContext<'_>,
        bands: &Bands,
        tile_active: impl Fn(Tile, &mut Vec<(usize, usize)>) + Sync,
    ) -> u64 {
        let width = self.width;
        let height = self.height;
        let pixels = width * height;
        if motion.current.len() < pixels
            || motion.previous.len() < pixels
            || motion.before_previous.len() < pixels
        {
            return 0;
        }
        let tile_side = self.tile_side();
        let reach = self.motion_reach();
        let reach_u = reach.unsigned_abs();
        let residual = u64::from(motion.residual);
        let tile_cols = width.div_ceil(tile_side);
        let tile_rows = height.div_ceil(tile_side);
        let row_jobs: Vec<usize> = (0..tile_rows).collect();

        // Phase 1: per-tile min/max bounds on `previous` (parallel, ~1 KB).
        let prev_bounds_rows: Vec<Vec<(u32, u32)>> = bands.run(row_jobs.clone(), |ty| {
            let y0 = ty * tile_side;
            let y1 = (y0 + tile_side).min(height);
            let mut row_bounds = Vec::with_capacity(tile_cols);
            for tx in 0..tile_cols {
                let x0 = tx * tile_side;
                let x1 = (x0 + tile_side).min(width);
                row_bounds.push(tile_min_max(
                    motion.previous,
                    width,
                    Tile { x0, x1, y0, y1 },
                ));
            }
            row_bounds
        });

        // Phase 2: filter active tiles with zero-shift check and exact min/max
        // range rejection over the reachable neighborhood before building any
        // integral images.
        let candidates_by_row: Vec<Vec<MotionCandidate>> = bands.run(row_jobs, |ty| {
            let y0 = ty * tile_side;
            let y1 = (y0 + tile_side).min(height);
            let mut row_candidates = Vec::new();
            for tx in 0..tile_cols {
                let x0 = tx * tile_side;
                let x1 = (x0 + tile_side).min(width);
                let tile = Tile { x0, x1, y0, y1 };
                let mut active = Vec::new();
                tile_active(tile, &mut active);
                if active.is_empty() {
                    continue;
                }
                let zero = Shift { dx: 0, dy: 0 };
                let zero_mean = mean_difference_bounded(
                    motion.current,
                    motion.previous,
                    width,
                    height,
                    tile,
                    zero,
                    residual,
                );
                if zero_mean == Some(0) {
                    continue;
                }
                let limit = zero_mean.map_or(residual, |m| m - 1);
                let (cur_min, cur_max) = tile_min_max(motion.current, width, tile);
                let (prev_min, prev_max) =
                    region_min_max(&prev_bounds_rows, tile_side, width, height, tile, reach_u);
                if (cur_min > prev_max && u64::from(cur_min - prev_max) > limit)
                    || (prev_min > cur_max && u64::from(prev_min - cur_max) > limit)
                {
                    continue;
                }
                row_candidates.push(MotionCandidate {
                    tile,
                    active,
                    zero_best: zero_mean,
                    limit,
                });
            }
            row_candidates
        });

        let candidates: Vec<MotionCandidate> = candidates_by_row.into_iter().flatten().collect();
        if candidates.is_empty() {
            return 0;
        }

        // Phase 3: build 2D summed-area tables lazily only when at least one
        // tile survives the exact range reject, then evaluate candidates in
        // parallel using an exact 4-quadrant triangle-inequality lower bound.
        let integrals = IntegralPlane::build(motion.current, width, height)
            .zip(IntegralPlane::build(motion.previous, width, height));
        let planes = MotionPlanes {
            current: motion.current,
            previous: motion.previous,
            integrals: integrals.as_ref(),
            width,
            height,
        };
        let per_tile = bands.run(candidates, |cand| {
            evaluate_motion_candidate(
                &planes,
                motion.before_previous,
                &cand,
                reach,
                motion.residual,
            )
        });
        per_tile.into_iter().sum()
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
    ) -> (usize, Vec<OfBox>) {
        let first_box_row = first_row / self.side;
        if over.band_inactive() {
            return (first_box_row * self.columns, Vec::new());
        }
        let rows = transitions.len() / self.width;
        let box_rows = (first_row + rows).div_ceil(self.side) - first_box_row;
        let mut boxes = vec![OfBox::default(); self.columns * box_rows];
        if self.width.is_multiple_of(64) && self.side.is_multiple_of(64) {
            let blocks_per_row = self.width / 64;
            let blocks_per_box = self.side / 64;
            for (row, tr_row) in transitions.chunks_exact(self.width).enumerate() {
                let box_row = (first_row + row) / self.side - first_box_row;
                let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                let row_block_base = row * blocks_per_row;
                for (bx, tr64) in tr_row.as_chunks::<64>().0.iter().enumerate() {
                    let mut r_flags = [0_u8; 64];
                    let mut f_flags = [0_u8; 64];
                    let mut any = 0_u8;
                    for k in 0..64 {
                        let r = u8::from(tr64[k] == Some(Direction::Rising));
                        let f = u8::from(tr64[k] == Some(Direction::Falling));
                        r_flags[k] = r;
                        f_flags[k] = f;
                        any |= r | f;
                    }
                    if any == 0 {
                        continue;
                    }
                    let active = over.block_active_mask_64(row_block_base + bx);
                    if active == 0 {
                        continue;
                    }
                    let r_mask = super::detection::pack_flags_64(&r_flags, 64);
                    let f_mask = super::detection::pack_flags_64(&f_flags, 64);
                    let of_box = &mut of_row[bx / blocks_per_box];
                    of_box[0] += (r_mask & active).count_ones();
                    of_box[1] += (f_mask & active).count_ones();
                }
            }
            return (first_box_row * self.columns, boxes);
        }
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
        (first_box_row * self.columns, boxes)
    }
}

/// Whether `tile` in `current` repeats within five steps along or against `shift`.
fn repeats_along_shift(
    current: &[u32],
    width: usize,
    height: usize,
    tile: Tile,
    shift: Shift,
    residual: u64,
) -> bool {
    (1..=5_isize).any(|step| {
        let forward = Shift {
            dx: shift.dx * step,
            dy: shift.dy * step,
        };
        let backward = Shift {
            dx: -shift.dx * step,
            dy: -shift.dy * step,
        };
        mean_difference_bounded(current, current, width, height, tile, forward, residual).is_some()
            || mean_difference_bounded(current, current, width, height, tile, backward, residual)
                .is_some()
    })
}

/// Mean absolute difference between `a(x, y)` and `b(x + shift.dx, y + shift.dy)` over
/// `tile`, returning `None` when fewer than half of `tile`'s pixels stay inside the frame
/// or when the mean would exceed `max_mean`.
fn mean_difference_bounded(
    a: &[u32],
    b: &[u32],
    width: usize,
    height: usize,
    tile: Tile,
    shift: Shift,
    max_mean: u64,
) -> Option<u64> {
    let tile_w = tile.x1 - tile.x0;
    let tile_h = tile.y1 - tile.y0;
    let ox0 = if shift.dx < 0 {
        tile.x0.max(shift.dx.unsigned_abs())
    } else {
        tile.x0
    };
    let ox1 = if shift.dx > 0 {
        tile.x1.min(width.saturating_sub(shift.dx.unsigned_abs()))
    } else {
        tile.x1
    };
    let oy0 = if shift.dy < 0 {
        tile.y0.max(shift.dy.unsigned_abs())
    } else {
        tile.y0
    };
    let oy1 = if shift.dy > 0 {
        tile.y1.min(height.saturating_sub(shift.dy.unsigned_abs()))
    } else {
        tile.y1
    };
    if ox0 >= ox1 || oy0 >= oy1 {
        return None;
    }
    let span_w = ox1 - ox0;
    let count = span_w * (oy1 - oy0);
    if count * 2 < tile_w * tile_h {
        return None;
    }
    let count_u64 = u64::try_from(count).expect("tile pixel count fits in u64");
    let max_sum = max_mean
        .saturating_mul(count_u64)
        .saturating_add(count_u64 - 1);
    let bx0 = ox0.checked_add_signed(shift.dx)?;
    let mut sum = 0_u64;
    for y in oy0..oy1 {
        let by = y.checked_add_signed(shift.dy)?;
        let a_row = &a[y * width + ox0..y * width + ox1];
        let b_row = &b[by * width + bx0..by * width + bx0 + span_w];
        for (&pa, &pb) in a_row.iter().zip(b_row) {
            sum += u64::from(pa.abs_diff(pb));
        }
        if sum > max_sum {
            return None;
        }
    }
    Some(sum / count_u64)
}

struct MotionCandidate {
    tile: Tile,
    active: Vec<(usize, usize)>,
    zero_best: Option<u64>,
    limit: u64,
}

/// 2D summed-area table for exact O(1) rectangle sums over a `u32` luminance plane.
struct IntegralPlane {
    stride: usize,
    sums: Vec<u64>,
}

impl IntegralPlane {
    fn build(plane: &[u32], width: usize, height: usize) -> Option<Self> {
        let pixels = width.checked_mul(height)?;
        if u128::try_from(pixels).ok()? * u128::from(u32::MAX) > u128::from(u64::MAX) {
            return None;
        }
        let stride = width + 1;
        let mut sums = vec![0_u64; stride * (height + 1)];
        for y in 0..height {
            let src_row = &plane[y * width..(y + 1) * width];
            let prev_start = y * stride;
            let cur_start = (y + 1) * stride;
            let mut row_acc = 0_u64;
            for x in 0..width {
                row_acc += u64::from(src_row[x]);
                sums[cur_start + x + 1] = sums[prev_start + x + 1] + row_acc;
            }
        }
        Some(Self { stride, sums })
    }

    #[inline]
    fn rect_sum(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> u64 {
        let top = y0 * self.stride;
        let bot = y1 * self.stride;
        self.sums[bot + x1] + self.sums[top + x0] - self.sums[top + x1] - self.sums[bot + x0]
    }
}

fn tile_min_max(plane: &[u32], width: usize, tile: Tile) -> (u32, u32) {
    let mut lo = u32::MAX;
    let mut hi = 0_u32;
    for y in tile.y0..tile.y1 {
        for &v in &plane[y * width + tile.x0..y * width + tile.x1] {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    (lo, hi)
}

fn region_min_max(
    bounds_rows: &[Vec<(u32, u32)>],
    tile_side: usize,
    width: usize,
    height: usize,
    tile: Tile,
    reach: usize,
) -> (u32, u32) {
    let rx0 = tile.x0.saturating_sub(reach) / tile_side;
    let rx1 = ((tile.x1 + reach).min(width).saturating_sub(1)) / tile_side;
    let ry0 = tile.y0.saturating_sub(reach) / tile_side;
    let ry1 = ((tile.y1 + reach).min(height).saturating_sub(1)) / tile_side;
    let mut lo = u32::MAX;
    let mut hi = 0_u32;
    for row in &bounds_rows[ry0..=ry1] {
        for &(bmin, bmax) in &row[rx0..=rx1] {
            lo = lo.min(bmin);
            hi = hi.max(bmax);
        }
    }
    (lo, hi)
}

struct MotionPlanes<'a> {
    current: &'a [u32],
    previous: &'a [u32],
    integrals: Option<&'a (IntegralPlane, IntegralPlane)>,
    width: usize,
    height: usize,
}

fn evaluate_motion_candidate(
    planes: &MotionPlanes<'_>,
    before_previous: &[u32],
    cand: &MotionCandidate,
    reach: isize,
    residual_u32: u32,
) -> u64 {
    let residual = u64::from(residual_u32);
    let Some((shift, _mean)) =
        best_shift_candidates(planes, cand.tile, reach, cand.zero_best, cand.limit)
    else {
        return 0;
    };
    if shift.dx == 0 && shift.dy == 0 {
        return 0;
    }
    // Backward check: the frame before `previous`, moved by the same shift,
    // must match `previous` within the residual.
    if mean_difference_bounded(
        planes.previous,
        before_previous,
        planes.width,
        planes.height,
        cand.tile,
        shift,
        residual,
    )
    .is_none()
    {
        return 0;
    }
    // Repeat test: content that repeats within 5 steps along or against
    // the shift is counted as flashing, not non-repeating motion.
    if repeats_along_shift(
        planes.current,
        planes.width,
        planes.height,
        cand.tile,
        shift,
        residual,
    ) {
        return 0;
    }
    let mut explained = 0_u64;
    for &(x, y) in &cand.active {
        let Some(other_x) = x.checked_add_signed(shift.dx) else {
            continue;
        };
        let Some(other_y) = y.checked_add_signed(shift.dy) else {
            continue;
        };
        if other_x < planes.width
            && other_y < planes.height
            && planes.current[y * planes.width + x]
                .abs_diff(planes.previous[other_y * planes.width + other_x])
                <= residual_u32
        {
            explained += 1;
        }
    }
    explained
}

#[inline]
fn mean_difference_with_integrals(
    planes: &MotionPlanes<'_>,
    tile: Tile,
    shift: Shift,
    max_mean: u64,
) -> Option<u64> {
    let tile_w = tile.x1 - tile.x0;
    let tile_h = tile.y1 - tile.y0;
    let ox0 = if shift.dx < 0 {
        tile.x0.max(shift.dx.unsigned_abs())
    } else {
        tile.x0
    };
    let ox1 = if shift.dx > 0 {
        tile.x1
            .min(planes.width.saturating_sub(shift.dx.unsigned_abs()))
    } else {
        tile.x1
    };
    let oy0 = if shift.dy < 0 {
        tile.y0.max(shift.dy.unsigned_abs())
    } else {
        tile.y0
    };
    let oy1 = if shift.dy > 0 {
        tile.y1
            .min(planes.height.saturating_sub(shift.dy.unsigned_abs()))
    } else {
        tile.y1
    };
    if ox0 >= ox1 || oy0 >= oy1 {
        return None;
    }
    let span_w = ox1 - ox0;
    let span_h = oy1 - oy0;
    let count = span_w * span_h;
    if count * 2 < tile_w * tile_h {
        return None;
    }
    let count_u64 = u64::try_from(count).expect("tile pixel count fits in u64");
    let max_sum = max_mean
        .saturating_mul(count_u64)
        .saturating_add(count_u64 - 1);
    let bx0 = ox0.checked_add_signed(shift.dx)?;
    let by0 = oy0.checked_add_signed(shift.dy)?;
    if let Some((ic, ip)) = planes.integrals {
        let oxm = ox0 + span_w / 2;
        let oym = oy0 + span_h / 2;
        let bx1 = bx0 + span_w;
        let by1 = by0 + span_h;
        let bxm = bx0 + span_w / 2;
        let bym = by0 + span_h / 2;
        let lower_bound = ic
            .rect_sum(ox0, oy0, oxm, oym)
            .abs_diff(ip.rect_sum(bx0, by0, bxm, bym))
            + ic.rect_sum(oxm, oy0, ox1, oym)
                .abs_diff(ip.rect_sum(bxm, by0, bx1, bym))
            + ic.rect_sum(ox0, oym, oxm, oy1)
                .abs_diff(ip.rect_sum(bx0, bym, bxm, by1))
            + ic.rect_sum(oxm, oym, ox1, oy1)
                .abs_diff(ip.rect_sum(bxm, bym, bx1, by1));
        if lower_bound > max_sum {
            return None;
        }
    }
    let width = planes.width;
    let mut sum = 0_u64;
    for y in oy0..oy1 {
        let by = y.checked_add_signed(shift.dy)?;
        let a_row = &planes.current[y * width + ox0..y * width + ox1];
        let b_row = &planes.previous[by * width + bx0..by * width + bx0 + span_w];
        for (&pa, &pb) in a_row.iter().zip(b_row) {
            sum += u64::from(pa.abs_diff(pb));
        }
        if sum > max_sum {
            return None;
        }
    }
    Some(sum / count_u64)
}

/// The whole-pixel shift, at most `reach` pixels each way, that best maps `previous` onto
/// `current` over `tile` within `residual`, given the already-tested `(0, 0)` result and
/// expanding outward by Chebyshev radius so ties pick the smallest shift.
fn best_shift_candidates(
    planes: &MotionPlanes<'_>,
    tile: Tile,
    reach: isize,
    zero_best: Option<u64>,
    mut limit: u64,
) -> Option<(Shift, u64)> {
    let mut best: Option<(Shift, u64)> = zero_best.map(|m| (Shift { dx: 0, dy: 0 }, m));
    for radius in 1..=reach {
        for dx in -radius..=radius {
            for dy in [-radius, radius] {
                let shift = Shift { dx, dy };
                if let Some(mean) = mean_difference_with_integrals(planes, tile, shift, limit) {
                    best = Some((shift, mean));
                    if mean == 0 {
                        return best;
                    }
                    limit = mean - 1;
                }
            }
        }
        for dy in (-(radius - 1))..radius {
            for dx in [-radius, radius] {
                let shift = Shift { dx, dy };
                if let Some(mean) = mean_difference_with_integrals(planes, tile, shift, limit) {
                    best = Some((shift, mean));
                    if mean == 0 {
                        return best;
                    }
                    limit = mean - 1;
                }
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integral_and_min_max_pruning_match_brute_force_best_shift() {
        let width = 32;
        let height = 24;
        let mut rng = 0x1234_5678_9abc_def0_u64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            u32::try_from(rng % 40_000).expect("fits")
        };
        let prev: Vec<u32> = (0..width * height).map(|_| next()).collect();
        let mut cur = vec![0_u32; width * height];
        // Pan by (3, -2) with slight noise inside the overlapping area.
        for y in 0..height {
            for x in 0..width {
                let px = x.saturating_add(3).min(width - 1);
                let py = y.saturating_sub(2);
                cur[y * width + x] = prev[py * width + px].saturating_add(next() % 15);
            }
        }
        let integrals = IntegralPlane::build(&cur, width, height)
            .zip(IntegralPlane::build(&prev, width, height));
        assert!(integrals.is_some());
        let tile = Tile {
            x0: 8,
            x1: 24,
            y0: 4,
            y1: 20,
        };
        let reach = 8_isize;
        let residual = 500_u64;

        // Brute-force reference without integral lower bound.
        let zero = Shift { dx: 0, dy: 0 };
        let zero_mean = mean_difference_bounded(&cur, &prev, width, height, tile, zero, residual);
        let limit = zero_mean.map_or(residual, |m| m - 1);
        let expected = best_shift_candidates(
            &MotionPlanes {
                current: &cur,
                previous: &prev,
                integrals: None,
                width,
                height,
            },
            tile,
            reach,
            zero_mean,
            limit,
        );
        let actual = best_shift_candidates(
            &MotionPlanes {
                current: &cur,
                previous: &prev,
                integrals: integrals.as_ref(),
                width,
                height,
            },
            tile,
            reach,
            zero_mean,
            limit,
        );
        assert_eq!(actual, expected);
        assert_eq!(actual.map(|(s, _)| s), Some(Shift { dx: 3, dy: -2 }));

        // High-contrast uniform flash: exact min/max reject must reject with zero shifts.
        let dark = vec![100_u32; width * height];
        let bright = vec![50_000_u32; width * height];
        let (cur_min, cur_max) = tile_min_max(&bright, width, tile);
        let (prev_min, prev_max) = tile_min_max(&dark, width, tile);
        assert!(cur_min > prev_max && u64::from(cur_min - prev_max) > residual);
        assert!(prev_min <= prev_max && cur_min <= cur_max);
    }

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
