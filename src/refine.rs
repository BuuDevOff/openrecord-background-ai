//! A mask fitted to the edges of its picture: a guided filter. It is fitted
//! on the small picture, and drawn with the brightness of the full one, which
//! is where the fine edges come from.

use crate::small::{stretched, Rgb};
use crate::spare::{self, give};

/// How flat a place has to be for its brightness to say nothing of an edge.
const FLAT: f32 = 4e-4;

/// A mask as two planes: at each pixel it is `slope` times the brightness
/// there plus `base`.
#[derive(Debug, Clone, PartialEq)]
pub struct Matte {
    pub width: usize,
    pub height: usize,
    pub planes: Vec<[f32; 2]>,
}

impl Matte {
    /// `mask`, of the size of `picture`, fitted to it; or only softened as
    /// much without `edges`. `coarse` is how many pixels of the picture one
    /// of the model's own covers.
    #[must_use]
    pub fn fitted(mask: &[f32], picture: &Rgb, luma: &[f32], coarse: usize, edges: bool) -> Self {
        Self::fitted_in(mask, picture, luma, coarse, edges, None)
    }

    /// [`Self::fitted`] in the memory of `recycled`, a matte nobody needs.
    #[must_use]
    pub fn fitted_in(
        mask: &[f32],
        picture: &Rgb,
        luma: &[f32],
        coarse: usize,
        edges: bool,
        recycled: Option<Self>,
    ) -> Self {
        let size = (picture.width, picture.height);
        let mut planes = recycled.map_or_else(Vec::new, |matte| matte.planes);
        planes.clear();
        if edges {
            // Larger, more of the room around the person mixes in.
            let radius = coarse.max(1);
            let mean = |plane: &[f32]| boxed(plane, size, radius);
            // The mean of the product of two planes; the product goes back.
            let mean_of = |a: &[f32], b: &[f32]| {
                let mut product = spare::plane(a.len());
                product.extend(a.iter().zip(b).map(|(a, b)| a * b));
                let mean = mean(&product);
                give(product);
                mean
            };
            let (mean_luma, mean_mask) = (mean(luma), mean(mask));
            let both = mean_of(luma, mask);
            let square = mean_of(luma, luma);
            let mut slope = spare::plane(mask.len());
            let mut base = spare::plane(mask.len());
            for n in 0..mask.len() {
                let together = both[n] - mean_luma[n] * mean_mask[n];
                let alone = (square[n] - mean_luma[n] * mean_luma[n]).max(0.0);
                let fitted = together / (alone + FLAT);
                slope.push(fitted);
                base.push(mean_mask[n] - fitted * mean_luma[n]);
            }
            let (mean_slope, mean_base) = (mean(&slope), mean(&base));
            planes.extend(mean_slope.iter().zip(&mean_base).map(|(a, b)| [*a, *b]));
            for plane in [
                mean_luma, mean_mask, both, square, slope, base, mean_slope, mean_base,
            ] {
                give(plane);
            }
        } else {
            let soft = boxed(mask, size, coarse / 2);
            planes.extend(soft.iter().map(|value| [0.0, *value]));
            give(soft);
        }
        Self {
            width: size.0,
            height: size.1,
            planes,
        }
    }

    /// One that keeps nothing: all of the picture is background.
    #[must_use]
    pub fn nothing() -> Self {
        Self {
            width: 1,
            height: 1,
            planes: vec![[0.0, 0.0]],
        }
    }

    /// The mask at a size and for a brightness, to look at in tests.
    #[must_use]
    pub fn at(&self, luma: &[f32], size: (usize, usize)) -> Vec<f32> {
        let plane = |which: usize| {
            let plane: Vec<f32> = self.planes.iter().map(|planes| planes[which]).collect();
            stretched(&plane, (self.width, self.height), size)
        };
        let (slope, base) = (plane(0), plane(1));
        let fitted = slope.iter().zip(&base).zip(luma);
        fitted
            .map(|((slope, base), luma)| (slope * luma + base).clamp(0.0, 1.0))
            .collect()
    }
}

/// `plane` with each pixel the mean of the square of `2 * radius + 1` around
/// it, cut at the borders. The time does not depend on the radius.
#[must_use]
pub fn boxed(plane: &[f32], (width, height): (usize, usize), radius: usize) -> Vec<f32> {
    let mut out = spare::plane(plane.len());
    if radius == 0 || plane.is_empty() {
        out.extend_from_slice(plane);
        return out;
    }
    let mut across = spare::plane(plane.len());
    across.resize(plane.len(), 0.0);
    let lines = plane
        .chunks_exact(width)
        .zip(across.chunks_exact_mut(width));
    for (line, out) in lines {
        let mut sum: f32 = line[..radius.min(width)].iter().sum();
        for x in 0..width {
            if x + radius < width {
                sum += line[x + radius];
            }
            if x > radius {
                sum -= line[x - radius - 1];
            }
            out[x] = sum * share(x, width, radius);
        }
    }
    // Whole lines at a time: the memory is read in order.
    let mut sums = spare::plane(width);
    sums.resize(width, 0.0);
    let add = |sums: &mut [f32], y: usize, sign: f32| {
        let line = &across[y * width..][..width];
        for (sum, value) in sums.iter_mut().zip(line) {
            *sum += value * sign;
        }
    };
    for y in 0..radius.min(height) {
        add(&mut sums, y, 1.0);
    }
    for y in 0..height {
        if y + radius < height {
            add(&mut sums, y + radius, 1.0);
        }
        if y > radius {
            add(&mut sums, y - radius - 1, -1.0);
        }
        let share = share(y, height, radius);
        out.extend(sums.iter().map(|sum| sum * share));
    }
    give(across);
    give(sums);
    out
}

/// One over how many pixels are within `radius` of `at`.
#[inline]
#[expect(clippy::cast_precision_loss, reason = "sides of pictures")]
fn share(at: usize, side: usize, radius: usize) -> f32 {
    let last = (at + radius).min(side - 1);
    1.0 / (last - at.saturating_sub(radius) + 1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compose::curve;
    use crate::settings::Settings;

    #[test]
    fn a_box_is_the_mean_around_each_pixel_borders_included() {
        assert!(boxed(&[1.0; 70], (10, 7), 3)
            .iter()
            .all(|value| (value - 1.0).abs() < 1e-5));
        let mut dot = vec![0.0; 25];
        dot[12] = 25.0;
        let spread = boxed(&dot, (5, 5), 1);
        assert!((spread[12] - 25.0 / 9.0).abs() < 1e-4);
        assert!((spread[6] - 25.0 / 9.0).abs() < 1e-4);
        assert!(spread[0].abs() < 1e-4 && spread[24].abs() < 1e-4);
        // A radius past the picture is its mean everywhere.
        assert!(boxed(&dot, (5, 5), 9)
            .iter()
            .all(|value| (value - 1.0).abs() < 1e-4));
    }

    const SIZE: (usize, usize) = (192, 108);

    /// How many pixels are wrong on each line, as drawn with the first
    /// settings, with the edges of the picture and without: a person at the
    /// right of a slanted edge, and a mask of 24 x 14 of them. `room` is the
    /// brightness of what is behind.
    fn wrong(room: impl Fn(usize, usize) -> u8) -> (f32, f32) {
        let mut data = Vec::new();
        let mut truth = Vec::new();
        for y in 0..SIZE.1 {
            for x in 0..SIZE.0 {
                let person = x > 60 + y / 3;
                data.extend([if person { 200 } else { room(x, y) }; 3]);
                truth.push(if person { 1.0 } else { 0.0 });
            }
        }
        let picture = Rgb {
            width: SIZE.0,
            height: SIZE.1,
            data,
        };
        let mask = stretched(&stretched(&truth, SIZE, (24, 14)), (24, 14), SIZE);
        let luma = picture.luma();
        let curve = curve(&Settings::default());
        let wrong = |edges: bool| {
            let matte = Matte::fitted(&mask, &picture, &luma, 8, edges);
            let drawn = matte.at(&luma, SIZE).into_iter();
            let drawn = drawn.map(|value| f32::from(curve[(value * 255.0) as usize]) / 255.0);
            let wrong: f32 = drawn.zip(&truth).map(|(a, b)| (a - b).abs()).sum();
            wrong / SIZE.1 as f32
        };
        (wrong(true), wrong(false))
    }

    #[test]
    fn a_coarse_mask_takes_the_edge_of_the_picture() {
        let (with, without) = wrong(|_, _| 40);
        assert!(with < 0.2 && without > 1.0, "a wall: {with}, {without}");
        let (with, without) = wrong(|x, y| if (x / 9 + y / 7) % 2 == 0 { 60 } else { 110 });
        assert!(with < 0.4 && without > 1.0, "shelves: {with}, {without}");
        // Where the room is as bright as the person the edge says nothing:
        // no worse than without it.
        let (with, without) = wrong(|_, _| 200);
        assert!(with < without * 1.2, "the same: {with}, {without}");
    }
}
