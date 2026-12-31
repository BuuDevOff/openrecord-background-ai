//! The picture drawn again over its new background.

use std::ops::Range;
use std::path::Path;

use image::ImageReader;

use crate::refine::{boxed, Matte};
use crate::settings::Settings;
use crate::small::{lerps, luma, mix, stretched, Rgb};

/// What stands behind the person.
#[derive(Debug, Clone, Copy)]
pub enum Back<'a> {
    /// Nothing: the scene below shows.
    Nothing,
    Color([u8; 3]),
    /// Three bytes a pixel, of the size of the picture.
    Picture(&'a [u8]),
    /// The room itself, out of focus.
    Blurred(&'a Room),
}

/// How much of the person each value of the mask keeps: the settings
/// Sensitivity and Feather.
#[must_use]
pub fn curve(settings: &Settings) -> [u8; 256] {
    // More sensitive takes more of a doubtful mask for the person.
    let middle = 0.9 - 0.8 * settings.sensitivity;
    let half = 0.02 + 0.48 * settings.feather;
    let (low, high) = ((middle - half).max(0.0), (middle + half).min(1.0));
    std::array::from_fn(|n| {
        #[expect(clippy::cast_precision_loss, reason = "0 to 255")]
        let at = ((n as f32 / 255.0 - low) / (high - low)).clamp(0.0, 1.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "0 to 255"
        )]
        let kept = (at * at * (3.0 - 2.0 * at) * 255.0 + 0.5) as u8;
        kept
    })
}

/// The room out of focus, small.
#[derive(Debug, Clone, PartialEq)]
pub struct Room {
    pub width: usize,
    pub height: usize,
    /// Red, green, blue and nothing: four numbers are as fast as three.
    pub data: Vec<[f32; 4]>,
}

/// What is kept of the pixels between two columns of the matte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keep {
    /// None of them: they are the room.
    Nothing,
    /// All of them, as they are.
    All,
    /// It has to be worked out for each.
    Some,
}

/// The values of a mask that `curve` turns to nothing and to all: up to the
/// first, and from the second.
fn ends(curve: &[u8; 256]) -> (f32, f32) {
    let nothing = curve.iter().filter(|&&kept| kept == 0).count();
    let whole = curve.iter().filter(|&&kept| kept == 255).count();
    #[expect(clippy::cast_precision_loss, reason = "0 to 255")]
    let part = |n: usize| n as f32 / 255.0;
    (part(nothing) - part(1), part(256 - whole))
}

/// Draw `rgba`, of `width` by `height`, over `back`, keeping what `matte` and
/// `curve` say is the person.
///
/// Most of a mask is all person or all room. Whatever the brightness of its
/// pixels, a stretch whose both ends say so is not worked out one by one.
///
/// # Panics
///
/// When `back` is not of the size it has to be.
pub fn compose(
    rgba: &mut [u8],
    (width, height): (usize, usize),
    matte: &Matte,
    curve: &[u8; 256],
    back: Back<'_>,
) {
    let columns = lerps(matte.width, width);
    let mut stretches: Vec<(Range<usize>, usize, usize)> = Vec::new();
    for (n, &(x, right, _)) in columns.iter().enumerate() {
        match stretches.last_mut() {
            Some((pixels, left, _)) if *left == x => pixels.end = n + 1,
            _ => stretches.push((n..n + 1, x, right)),
        }
    }
    let (nothing, whole) = ends(curve);
    let mut planes = vec![[0.0_f32; 2]; matte.width];
    let mut kept = vec![0_u8; width];
    let mut behind = Behind::new(back, (width, height));
    let lines = rgba.chunks_exact_mut(width * 4);
    for ((n, line), (y, below, t)) in lines.enumerate().zip(lerps(matte.height, height)) {
        let line = line.as_chunks_mut::<4>().0;
        between(&matte.planes, matte.width, (y, below, t), &mut planes);
        behind.line(n);
        let said = |(_, x, right): &(Range<usize>, usize, usize)| {
            // A mask is `slope` times 0 to 1, plus `base`.
            let ends = [planes[*x], planes[*right]];
            let least = |[slope, base]: [f32; 2]| base + slope.min(0.0);
            let most = |[slope, base]: [f32; 2]| base + slope.max(0.0);
            if ends.iter().all(|end| most(*end) <= nothing) {
                Keep::Nothing
            } else if ends.iter().all(|end| least(*end) >= whole) {
                Keep::All
            } else {
                Keep::Some
            }
        };
        for alike in stretches.chunk_by(|a, b| said(a) == said(b)) {
            let pixels = alike[0].0.start..alike[alike.len() - 1].0.end;
            match said(&alike[0]) {
                Keep::All => {}
                Keep::Nothing => behind.fill(&mut line[pixels.clone()], pixels.start),
                Keep::Some => {
                    let kept = &mut kept[pixels.clone()];
                    let places = kept.iter_mut().zip(&columns[pixels.clone()]);
                    for ((kept, &(x, right, s)), pixel) in places.zip(&line[pixels.clone()]) {
                        let [slope, base] = lerp(planes[x], planes[right], s);
                        let mask = slope * luma(pixel[0], pixel[1], pixel[2]) + base;
                        *kept = curve[usize::from(byte(mask * 255.0))];
                    }
                    behind.mix(&mut line[pixels.clone()], pixels.start, kept);
                }
            }
        }
    }
}

/// What is behind the line being drawn.
struct Behind<'a> {
    back: Back<'a>,
    width: usize,
    /// The number of the line.
    n: usize,
    /// For a room out of focus: the place of each line and column in it, and
    /// the line of it that is drawn.
    rows: Vec<(usize, usize, f32)>,
    columns: Vec<(usize, usize, f32)>,
    room: Vec<[f32; 4]>,
}

impl<'a> Behind<'a> {
    fn new(back: Back<'a>, (width, height): (usize, usize)) -> Self {
        let (rows, columns, room) = match back {
            Back::Blurred(room) => (
                lerps(room.height, height),
                lerps(room.width, width),
                vec![[0.0; 4]; room.width],
            ),
            _ => Default::default(),
        };
        Self {
            back,
            width,
            n: 0,
            rows,
            columns,
            room,
        }
    }

    /// Go to the line `n`.
    fn line(&mut self, n: usize) {
        self.n = n;
        if let Back::Blurred(room) = self.back {
            between(&room.data, room.width, self.rows[n], &mut self.room);
        }
    }

    /// The colors behind the pixels of the line from `start` on.
    fn blurred(&self, start: usize) -> impl Iterator<Item = [u8; 3]> + '_ {
        self.columns[start..].iter().map(|&(x, right, s)| {
            let [red, green, blue, _] = lerp(self.room[x], self.room[right], s);
            [byte(red), byte(green), byte(blue)]
        })
    }

    fn picture(&self, picture: &'a [u8], start: usize) -> &'a [[u8; 3]] {
        let line = &picture[self.n * self.width * 3..][..self.width * 3];
        &line.as_chunks::<3>().0[start..]
    }

    /// Put what is behind in place of `pixels`, which start at `start`.
    fn fill(&self, pixels: &mut [[u8; 4]], start: usize) {
        let put = |pixel: &mut [u8; 4], [red, green, blue]: [u8; 3]| {
            *pixel = [red, green, blue, pixel[3]];
        };
        match self.back {
            Back::Nothing => pixels.iter_mut().for_each(|pixel| pixel[3] = 0),
            Back::Color(color) => pixels.iter_mut().for_each(|pixel| put(pixel, color)),
            Back::Picture(picture) => {
                let colors = self.picture(picture, start);
                for (pixel, color) in pixels.iter_mut().zip(colors) {
                    put(pixel, *color);
                }
            }
            Back::Blurred(_) => {
                for (pixel, color) in pixels.iter_mut().zip(self.blurred(start)) {
                    put(pixel, color);
                }
            }
        }
    }

    /// Put `pixels`, which start at `start`, over what is behind, as much of
    /// each as `kept` says.
    fn mix(&self, pixels: &mut [[u8; 4]], start: usize, kept: &[u8]) {
        let pixels = pixels.iter_mut().zip(kept);
        match self.back {
            Back::Nothing => {
                for (pixel, &kept) in pixels {
                    pixel[3] = shared(u32::from(pixel[3]) * u32::from(kept));
                }
            }
            Back::Color(color) => {
                for (pixel, &kept) in pixels {
                    over(pixel, color, kept);
                }
            }
            Back::Picture(picture) => {
                let colors = self.picture(picture, start);
                for ((pixel, &kept), color) in pixels.zip(colors) {
                    over(pixel, *color, kept);
                }
            }
            Back::Blurred(_) => {
                for ((pixel, &kept), color) in pixels.zip(self.blurred(start)) {
                    over(pixel, color, kept);
                }
            }
        }
    }
}

/// The line between two lines of a small plane.
fn between<const N: usize>(
    plane: &[[f32; N]],
    width: usize,
    (y, below, t): (usize, usize, f32),
    into: &mut [[f32; N]],
) {
    let lines = plane[y * width..].iter().zip(&plane[below * width..]);
    for (into, (top, bottom)) in into.iter_mut().zip(lines) {
        *into = lerp(*top, *bottom, t);
    }
}

#[inline]
fn lerp<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
    std::array::from_fn(|n| mix(a[n], b[n], t))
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

/// `product` over 255, rounded.
#[inline]
#[expect(clippy::cast_possible_truncation, reason = "at most 255")]
fn shared(product: u32) -> u8 {
    (((product + 128) * 257) >> 16) as u8
}

/// The pixel over an opaque `color`. Its own transparency stays.
#[inline]
fn over(pixel: &mut [u8; 4], color: [u8; 3], kept: u8) {
    let kept = u32::from(kept);
    for (channel, behind) in pixel.iter_mut().zip(color) {
        *channel = shared(u32::from(*channel) * kept + u32::from(behind) * (255 - kept));
    }
}

/// The room of `picture` out of focus, `strength` from 0 to 1. Only what is
/// behind the person is mixed: the person leaves no halo around them. All of
/// the picture is, for a matte of another size.
///
/// It is worked out at half the size: nothing of it is sharp.
#[must_use]
pub fn blurred(picture: &Rgb, luma: &[f32], matte: &Matte, strength: f32) -> Room {
    let size = (picture.width, picture.height);
    let half = (size.0.div_ceil(2), size.1.div_ceil(2));
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a part of the side of a small picture"
    )]
    let radius = 1 + (strength * half.0.max(half.1) as f32 / 16.0) as usize;
    // A little of everything, for the places with nothing but the person.
    const LEAST: f32 = 0.002;
    let room = if (matte.width, matte.height) == size {
        let planes = matte.planes.iter().zip(luma);
        let room: Vec<f32> = planes
            .map(|([slope, base], luma)| (1.0 - (slope * luma + base).clamp(0.0, 1.0)) + LEAST)
            .collect();
        stretched(&room, size, half)
    } else {
        vec![1.0; half.0 * half.1]
    };
    let soften = |mut plane: Vec<f32>| {
        for _ in 0..3 {
            plane = boxed(&plane, half, radius);
        }
        plane
    };
    let picture = picture.resized(half);
    let pixels = picture.data.as_chunks::<3>().0;
    let channel = |n: usize| {
        let weighted = pixels.iter().zip(&room);
        soften(weighted.map(|(p, room)| f32::from(p[n]) * room).collect())
    };
    let colors = [channel(0), channel(1), channel(2)];
    let room = soften(room);
    let mixed = room.iter().enumerate();
    let data = mixed.map(|(n, room)| {
        let [red, green, blue] = [0, 1, 2].map(|channel| colors[channel][n] / room);
        [red, green, blue, 0.0]
    });
    Room {
        width: half.0,
        height: half.1,
        data: data.collect(),
    }
}

/// The largest background picture taken, on a side.
const LARGEST: u32 = 8192;

/// The user's background picture, filling `size` and cut to its shape.
pub fn background(file: &Path, size: (usize, usize)) -> Result<Vec<u8>, String> {
    let mut reader = ImageReader::open(file)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|error| error.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(LARGEST);
    limits.max_image_height = Some(LARGEST);
    reader.limits(limits);
    let picture = reader.decode().map_err(|error| error.to_string())?;
    let side = |side: usize| u32::try_from(side).map_err(|error| error.to_string());
    let filled = picture.resize_to_fill(
        side(size.0)?,
        side(size.1)?,
        image::imageops::FilterType::Triangle,
    );
    Ok(filled.into_rgb8().into_raw())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    const SIZE: (usize, usize) = (64, 36);

    /// The left half is the person.
    fn half() -> Matte {
        let line = (0..16).map(|x| [0.0, if x < 8 { 1.0 } else { 0.0 }]);
        Matte {
            width: 16,
            height: 9,
            planes: line.collect::<Vec<_>>().repeat(9),
        }
    }

    fn drawn(back: Back<'_>, alpha: u8) -> Vec<[u8; 4]> {
        let mut rgba = [10, 200, 30, alpha].repeat(SIZE.0 * SIZE.1);
        compose(&mut rgba, SIZE, &half(), &curve(&Settings::default()), back);
        rgba.as_chunks::<4>().0.to_vec()
    }

    #[test]
    fn the_person_stays_as_they_are_over_each_background() {
        let person = 10 * 64 + 5;
        let room = 10 * 64 + 60;
        let plain = Room {
            width: 16,
            height: 9,
            data: vec![[7.0; 4]; 16 * 9],
        };
        for back in [
            Back::Nothing,
            Back::Color([1, 2, 3]),
            Back::Picture(&[9; 64 * 36 * 3]),
            Back::Blurred(&plain),
        ] {
            let picture = drawn(back, 255);
            assert_eq!(picture[person], [10, 200, 30, 255], "{back:?}");
            let behind = match back {
                Back::Nothing => [10, 200, 30, 0],
                Back::Color(_) => [1, 2, 3, 255],
                Back::Picture(_) => [9, 9, 9, 255],
                Back::Blurred(_) => [7, 7, 7, 255],
            };
            assert_eq!(picture[room], behind, "{back:?}");
        }
        // A source already half transparent stays so.
        assert_eq!(drawn(Back::Nothing, 128)[person][3], 128);
        assert_eq!(drawn(Back::Color([1, 2, 3]), 128)[room], [1, 2, 3, 128]);
    }

    /// The stretches passed over give what each pixel worked out alone does.
    #[test]
    fn nothing_is_lost_by_passing_stretches_over() {
        const SMALL: (usize, usize) = (24, 14);
        let mut seed = 1_u32;
        let mut any = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 65_535.0
        };
        // All person, all room, and all there is between them.
        let planes = (0..SMALL.0 * SMALL.1).map(|n| match n / 5 % 4 {
            0 => [0.0, 0.0],
            1 => [0.0, 1.0],
            2 => [any() * 6.0 - 3.0, any() * 4.0 - 2.0],
            _ => [any() * 0.4 - 0.2, any()],
        });
        let matte = Matte {
            width: SMALL.0,
            height: SMALL.1,
            planes: planes.collect(),
        };
        let mut seen = 40_u8;
        let picture: Vec<u8> = (0..SIZE.0 * SIZE.1 * 4)
            .map(|_| {
                seen = seen.wrapping_mul(109).wrapping_add(57);
                seen
            })
            .collect();
        for (sensitivity, feather) in [(0.5, 0.3), (0.0, 0.0), (1.0, 1.0)] {
            let curve = curve(&Settings {
                sensitivity,
                feather,
                ..Settings::default()
            });
            let mut drawn = picture.clone();
            compose(&mut drawn, SIZE, &matte, &curve, Back::Color([9, 99, 199]));
            let luma: Vec<f32> = picture
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| luma(p[0], p[1], p[2]))
                .collect();
            let masks = matte.at(&luma, SIZE);
            let pixels = picture
                .as_chunks::<4>()
                .0
                .iter()
                .zip(drawn.as_chunks::<4>().0);
            for ((from, to), mask) in pixels.zip(masks) {
                let kept = f32::from(curve[usize::from(byte(mask * 255.0))]) / 255.0;
                for (n, color) in [9.0, 99.0, 199.0].into_iter().enumerate() {
                    let wanted = mix(color, f32::from(from[n]), kept);
                    let off = (f32::from(to[n]) - wanted).abs();
                    // The two add up in another order: a mask may be off by
                    // its last step, which is worth more on a hard edge.
                    let step = if feather == 0.0 { 40.0 } else { 9.0 };
                    assert!(off <= step, "{off} at {mask}");
                }
                assert_eq!(from[3], to[3]);
            }
        }
    }

    #[test]
    fn sensitivity_keeps_more_and_feather_softens() {
        let with = |sensitivity, feather| {
            curve(&Settings {
                sensitivity,
                feather,
                ..Settings::default()
            })
        };
        for sensitivity in [0.0, 0.5, 1.0] {
            for feather in [0.0, 0.5, 1.0] {
                let curve = with(sensitivity, feather);
                assert_eq!((curve[0], curve[255]), (0, 255));
                assert!(curve.windows(2).all(|pair| pair[0] <= pair[1]));
            }
        }
        assert!(with(0.8, 0.2)[100] > with(0.5, 0.2)[100]);
        let soft = |curve: [u8; 256]| curve.iter().filter(|v| (1..255).contains(*v)).count();
        assert!(soft(with(0.5, 0.8)) > 2 * soft(with(0.5, 0.1)));
    }

    #[test]
    fn a_blurred_room_takes_nothing_of_the_person() {
        // A white person on the left of a black room.
        let picture = Rgb {
            width: 16,
            height: 9,
            data: (0..16 * 9)
                .flat_map(|n| [if n % 16 < 8 { 255 } else { 0 }; 3])
                .collect(),
        };
        let room = blurred(&picture, &picture.luma(), &half(), 0.5);
        assert_eq!((room.width, room.height), (8, 5));
        let halo = room.data[2 * 8 + 4][0];
        assert!(halo < 6.0, "a halo: {halo}");
        assert!(room.data[2 * 8 + 7][0] < 1.0);
    }

    #[test]
    fn a_background_picture_fills_the_frame_and_a_bad_one_says_why() {
        let folder = std::env::temp_dir().join(format!("or-bg-ai-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("wide.png");
        image::RgbImage::from_pixel(300, 40, image::Rgb([5, 6, 7]))
            .save(&file)
            .unwrap();
        let filled = background(&file, SIZE).unwrap();
        assert_eq!(filled, [5, 6, 7].repeat(SIZE.0 * SIZE.1));
        std::fs::write(&file, b"not a picture").unwrap();
        assert!(background(&file, SIZE).is_err());
        assert!(background(&folder.join("none.png"), SIZE).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
