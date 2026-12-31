//! Small pictures: what the model sees, and what tells whether a picture
//! changed.

/// A picture of three bytes a pixel, red first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgb {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

/// The sides of a picture made to fit `long` pixels, never larger than it is.
#[must_use]
pub fn fitted((width, height): (usize, usize), long: usize) -> (usize, usize) {
    let longest = width.max(height).max(1);
    let long = long.min(longest);
    let side = |side: usize| ((side * long + longest / 2) / longest).max(1);
    (side(width), side(height))
}

/// Most pixels read in each direction for one pixel of a small picture.
const SAMPLES: usize = 3;

impl Rgb {
    /// `rgba`, of `width` by `height`, made `to` large. Each pixel is the
    /// mean of up to 3 x 3 pixels spread over its place.
    ///
    /// # Panics
    ///
    /// When `rgba` is shorter than its size says, or `to` is empty.
    #[must_use]
    pub fn shrunk(rgba: &[u8], (width, height): (usize, usize), to: (usize, usize)) -> Self {
        let columns = places(width, to.0);
        let rows = places(height, to.1);
        let mut data = Vec::with_capacity(to.0 * to.1 * 3);
        for row in rows.as_chunks::<SAMPLES>().0 {
            let lines: [&[u8]; SAMPLES] =
                std::array::from_fn(|n| &rgba[row[n] * width * 4..][..width * 4]);
            for column in columns.as_chunks::<SAMPLES>().0 {
                let mut sum = [0_u32; 3];
                for line in lines {
                    for &x in column {
                        let pixel = &line[x * 4..x * 4 + 3];
                        for (sum, &byte) in sum.iter_mut().zip(pixel) {
                            *sum += u32::from(byte);
                        }
                    }
                }
                #[expect(clippy::cast_possible_truncation, reason = "a mean of bytes")]
                data.extend(sum.map(|sum| ((sum + 4) / 9) as u8));
            }
        }
        Self {
            width: to.0,
            height: to.1,
            data,
        }
    }

    /// The same picture at another size, for the input of a model.
    #[must_use]
    pub fn resized(&self, to: (usize, usize)) -> Self {
        if to == (self.width, self.height) {
            return self.clone();
        }
        let columns = lerps(self.width, to.0);
        let mut data = Vec::with_capacity(to.0 * to.1 * 3);
        for (y, below, t) in lerps(self.height, to.1) {
            let line = |y: usize| &self.data[y * self.width * 3..][..self.width * 3];
            let (top, bottom) = (line(y), line(below));
            for &(x, right, s) in &columns {
                for channel in 0..3 {
                    let at = |line: &[u8], x: usize| f32::from(line[x * 3 + channel]);
                    let upper = mix(at(top, x), at(top, right), s);
                    let lower = mix(at(bottom, x), at(bottom, right), s);
                    data.push(byte(mix(upper, lower, t)));
                }
            }
        }
        Self {
            width: to.0,
            height: to.1,
            data,
        }
    }

    /// The brightness of each pixel, 0 to 1.
    #[must_use]
    pub fn luma(&self) -> Vec<f32> {
        let pixels = self.data.as_chunks::<3>().0;
        pixels.iter().map(|&[r, g, b]| luma(r, g, b)).collect()
    }
}

/// The brightness of a color, 0 to 1, with the weights of BT.709.
#[inline]
#[must_use]
pub fn luma(red: u8, green: u8, blue: u8) -> f32 {
    let sum = 54 * u32::from(red) + 183 * u32::from(green) + 19 * u32::from(blue);
    #[expect(clippy::cast_precision_loss, reason = "at most 65,280")]
    let sum = sum as f32;
    sum / 65_280.0
}

/// One channel, such as a mask, at another size.
#[must_use]
pub fn stretched(plane: &[f32], from: (usize, usize), to: (usize, usize)) -> Vec<f32> {
    if from == to {
        return plane.to_vec();
    }
    let columns = lerps(from.0, to.0);
    let mut out = Vec::with_capacity(to.0 * to.1);
    for (y, below, t) in lerps(from.1, to.1) {
        let (top, bottom) = (&plane[y * from.0..], &plane[below * from.0..]);
        out.extend(columns.iter().map(|&(x, right, s)| {
            mix(
                mix(top[x], top[right], s),
                mix(bottom[x], bottom[right], s),
                t,
            )
        }));
    }
    out
}

/// For each of `to` pixels, the two of `from` it lies between and how far it
/// is from the first, centers aligned.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "sides of pictures, never negative here"
)]
#[must_use]
pub fn lerps(from: usize, to: usize) -> Vec<(usize, usize, f32)> {
    let step = from as f32 / to as f32;
    let last = from - 1;
    (0..to)
        .map(|n| {
            let at = ((n as f32 + 0.5) * step - 0.5).clamp(0.0, last as f32);
            let first = at as usize;
            (first, (first + 1).min(last), at - first as f32)
        })
        .collect()
}

#[inline]
#[must_use]
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cast of a float to a byte keeps it within 0 to 255"
)]
fn byte(value: f32) -> u8 {
    (value + 0.5) as u8
}

/// The three places read for each of `to` pixels made from `from`.
fn places(from: usize, to: usize) -> Vec<usize> {
    let place = |n: usize| ((2 * n + 1) * from / (2 * to * SAMPLES)).min(from - 1);
    (0..to * SAMPLES).map(place).collect()
}

/// How a picture differs from an earlier one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// By no more than the noise of a camera.
    None,
    Some,
    /// It shows something else.
    Cut,
}

/// The side of the squares two pictures are compared by.
const SQUARE: usize = 16;
/// The mean difference of a square that counts as a change, of 255.
const CHANGED: u32 = 3;
/// The one that counts as another picture.
const OTHER: u32 = 32;

/// How `new` differs from `old`. Square by square, so that a hand that moves
/// counts though the rest is still.
#[must_use]
pub fn change(old: &Rgb, new: &Rgb) -> Change {
    if (old.width, old.height) != (new.width, new.height) {
        return Change::Cut;
    }
    let across = new.width.div_ceil(SQUARE);
    let down = new.height.div_ceil(SQUARE);
    let mut sums = vec![(0_u32, 0_u32); across * down];
    let stride = new.width * 3;
    let lines = old
        .data
        .chunks_exact(stride)
        .zip(new.data.chunks_exact(stride));
    for (y, (old, new)) in lines.enumerate() {
        let squares = old.chunks(SQUARE * 3).zip(new.chunks(SQUARE * 3));
        for (x, (old, new)) in squares.enumerate() {
            let differences = old.iter().zip(new).map(|(a, b)| u32::from(a.abs_diff(*b)));
            let (sum, count) = &mut sums[y / SQUARE * across + x];
            *sum += differences.sum::<u32>();
            *count += u32::try_from(new.len()).unwrap_or(u32::MAX);
        }
    }
    let over = |limit: u32| {
        let over = sums.iter().filter(|(sum, count)| *sum > limit * count);
        over.count()
    };
    if over(OTHER) * 5 > sums.len() * 3 {
        Change::Cut
    } else if over(CHANGED) > 0 {
        Change::Some
    } else {
        Change::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: usize, height: usize, color: [u8; 3]) -> Rgb {
        let data = color.repeat(width * height);
        Rgb {
            width,
            height,
            data,
        }
    }

    #[test]
    fn a_picture_fits_either_way_up_and_never_grows() {
        assert_eq!(fitted((1920, 1080), 384), (384, 216));
        assert_eq!(fitted((1080, 1920), 384), (216, 384));
        assert_eq!(fitted((64, 36), 384), (64, 36));
        assert_eq!(fitted((1920, 1), 256), (256, 1));
    }

    #[test]
    fn a_small_picture_keeps_the_colors_where_they_were() {
        // Left half red, right half blue.
        let mut rgba = Vec::new();
        for _ in 0..90 {
            rgba.extend([255, 0, 0, 255].repeat(80));
            rgba.extend([0, 0, 255, 255].repeat(80));
        }
        let small = Rgb::shrunk(&rgba, (160, 90), (16, 9));
        assert_eq!(small.data.len(), 16 * 9 * 3);
        assert_eq!(small.data[..3], [255, 0, 0]);
        assert_eq!(small.data[15 * 3..16 * 3], [0, 0, 255]);
        let back = small.resized((160, 90));
        assert_eq!(back.data[..3], [255, 0, 0]);
        assert_eq!(back.data[159 * 3..160 * 3], [0, 0, 255]);
        // The same size reads each pixel as it is.
        let same = Rgb::shrunk(&rgba, (160, 90), (160, 90));
        assert_eq!(same.data[79 * 3..81 * 3], [255, 0, 0, 0, 0, 255]);
    }

    #[test]
    fn a_mask_is_stretched_smoothly() {
        let wide = stretched(&[0.0, 1.0], (2, 1), (8, 2));
        assert_eq!(wide.len(), 16);
        assert!(wide[..8].windows(2).all(|pair| pair[0] <= pair[1]));
        assert!(wide[0].abs() < 1e-6 && (wide[7] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn noise_is_no_change_a_hand_is_and_another_scene_is_a_cut() {
        let still = plain(128, 72, [90, 90, 90]);
        let mut noisy = still.clone();
        for (n, byte) in noisy.data.iter_mut().enumerate() {
            *byte = byte.saturating_add_signed(((n * 7919 % 5) as i8) - 2);
        }
        assert_eq!(change(&still, &noisy), Change::None);
        let mut hand = still.clone();
        for y in 20..36 {
            hand.data[(y * 128 + 40) * 3..(y * 128 + 56) * 3].fill(200);
        }
        assert_eq!(change(&still, &hand), Change::Some);
        assert_eq!(change(&still, &plain(128, 72, [220, 200, 20])), Change::Cut);
        assert_eq!(change(&still, &plain(72, 128, [90, 90, 90])), Change::Cut);
    }
}
