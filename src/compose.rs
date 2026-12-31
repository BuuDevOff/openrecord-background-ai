//! The picture drawn again over its new background.

use std::ops::Range;
use std::path::Path;

use image::ImageReader;

use crate::refine::{boxed, Matte};
use crate::settings::Settings;
use crate::small::{lerps, luma, mix, stretched, Rgb};
use crate::spare::{self, give, Lerps};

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
    size: (usize, usize),
    matte: &Matte,
    curve: &[u8; 256],
    back: Back<'_>,
) {
    compose_with(rgba, size, matte, curve, back, &mut Scratch::default());
}

/// What drawing needs, kept from one picture to the next.
#[derive(Debug, Default)]
pub struct Scratch {
    stretches: Vec<(Range<usize>, usize, usize)>,
    planes: Vec<[f32; 2]>,
    kept: Vec<u8>,
    room: RoomLine,
    /// The picture at half the size, for the room out of focus.
    half: Rgb,
}

/// [`compose`] in the memory of `scratch`.
///
/// # Panics
///
/// When `back` is not of the size it has to be.
pub fn compose_with(
    rgba: &mut [u8],
    (width, height): (usize, usize),
    matte: &Matte,
    curve: &[u8; 256],
    back: Back<'_>,
    scratch: &mut Scratch,
) {
    let Scratch {
        stretches,
        planes,
        kept,
        room,
        ..
    } = scratch;
    let columns = lerps(matte.width, width);
    stretches.clear();
    for (n, &(x, right, _)) in columns.iter().enumerate() {
        match stretches.last_mut() {
            Some((pixels, left, _)) if *left == x => pixels.end = n + 1,
            _ => stretches.push((n..n + 1, x, right)),
        }
    }
    let (nothing, whole) = ends(curve);
    planes.clear();
    planes.resize(matte.width, [0.0_f32; 2]);
    kept.clear();
    kept.resize(width, 0_u8);
    let mut behind = Behind::new(back, (width, height), std::mem::take(room));
    let rows = lerps(matte.height, height);
    let lines = rgba.chunks_exact_mut(width * 4);
    for ((n, line), &(y, below, t)) in lines.enumerate().zip(rows.iter()) {
        let line = line.as_chunks_mut::<4>().0;
        between(&matte.planes, matte.width, (y, below, t), planes);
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
    *room = behind.line;
}

/// What is behind the line being drawn.
struct Behind<'a> {
    back: Back<'a>,
    width: usize,
    /// The number of the line.
    n: usize,
    /// For a room out of focus: the place in it of one line and one column in
    /// four of the picture, and memory for its lines.
    rows: Option<Lerps>,
    columns: Option<Lerps>,
    line: RoomLine,
}

/// Memory for the lines of the room: [`Behind`] has it while it draws.
#[derive(Debug, Default)]
struct RoomLine {
    /// A line of the room as it is kept, small.
    room: Vec<[f32; 4]>,
    /// The same, a color for each four pixels of the picture, in 256ths.
    coarse: Vec<[u32; 3]>,
    /// Two lines of the picture four lines apart, and which they are.
    drawn: [Vec<[u8; 3]>; 2],
    held: [usize; 2],
    /// The line being drawn, between those two.
    wide: Vec<[u8; 3]>,
}

/// How much a pixel takes of the group of four after the one it leans on, in
/// eighths, and whether it leans on the group before its own. The middle of
/// a group is a pixel and a half from its start.
const LEANS: [(bool, u32); 4] = [(true, 5), (true, 7), (false, 1), (false, 3)];

impl<'a> Behind<'a> {
    /// `line` is memory for the lines of the room.
    fn new(back: Back<'a>, (width, height): (usize, usize), mut line: RoomLine) -> Self {
        let (rows, columns) = match back {
            Back::Blurred(room) => {
                let groups = width.div_ceil(4);
                line.room.clear();
                line.room.resize(room.width, [0.0; 4]);
                line.coarse.clear();
                line.coarse.resize(groups, [0; 3]);
                for drawn in line.drawn.iter_mut().chain([&mut line.wide]) {
                    drawn.clear();
                    drawn.resize(groups * 4, [0; 3]);
                }
                line.held = [usize::MAX; 2];
                (
                    Some(lerps(room.height, height.div_ceil(4))),
                    Some(lerps(room.width, groups)),
                )
            }
            _ => (None, None),
        };
        Self {
            back,
            width,
            n: 0,
            rows,
            columns,
            line,
        }
    }

    /// Go to the line `n`.
    ///
    /// A room out of focus has nothing sharp in it. It is worked out for one
    /// line in four and one pixel in four, and spread between them in whole
    /// numbers: short loops without a table, which the compiler turns into
    /// wide instructions. A side that is not a multiple of four stretches
    /// the room by up to three pixels.
    fn line(&mut self, n: usize) {
        self.n = n;
        let (Back::Blurred(room), Some(rows), Some(columns)) =
            (self.back, &self.rows, &self.columns)
        else {
            return;
        };
        let (before, eighths) = LEANS[n % 4];
        let last = rows.len() - 1;
        let first = (n / 4).saturating_sub(usize::from(before)).min(last);
        let second = (n / 4 + usize::from(!before)).min(last);
        let line = &mut self.line;
        // The lines go down: the second of one is the first of the next.
        if line.held[0] != first && line.held[1] == first {
            line.drawn.swap(0, 1);
            line.held.swap(0, 1);
        }
        for (slot, wanted) in [first, second].into_iter().enumerate() {
            if line.held[slot] == wanted {
                continue;
            }
            line.held[slot] = wanted;
            between(&room.data, room.width, rows[wanted], &mut line.room);
            for (coarse, &(x, right, s)) in line.coarse.iter_mut().zip(columns.iter()) {
                let [red, green, blue, _] = lerp(line.room[x], line.room[right], s);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a color, 0 to 255, in 256ths"
                )]
                let part = |value: f32| (value.clamp(0.0, 255.0) * 256.0) as u32;
                *coarse = [part(red), part(green), part(blue)];
            }
            let end = line.coarse.len() - 1;
            let groups = line.drawn[slot].as_chunks_mut::<4>().0;
            for (k, group) in groups.iter_mut().enumerate() {
                let near = [k.saturating_sub(1), k, (k + 1).min(end)].map(|k| line.coarse[k]);
                for (pixel, (before, eighths)) in group.iter_mut().zip(LEANS) {
                    let (a, b) = if before {
                        (near[0], near[1])
                    } else {
                        (near[1], near[2])
                    };
                    #[expect(clippy::cast_possible_truncation, reason = "at most 255")]
                    let mixed =
                        |c: usize| ((a[c] * (8 - eighths) + b[c] * eighths + 1024) >> 11) as u8;
                    *pixel = [mixed(0), mixed(1), mixed(2)];
                }
            }
        }
        let [above, below] = &line.drawn;
        let bytes = above.as_flattened().iter().zip(below.as_flattened());
        #[expect(clippy::cast_possible_truncation, reason = "eighths of bytes")]
        let (near, far) = (8 - eighths as u16, eighths as u16);
        for (byte, (above, below)) in line.wide.as_flattened_mut().iter_mut().zip(bytes) {
            #[expect(clippy::cast_possible_truncation, reason = "at most 255")]
            let mixed = ((u16::from(*above) * near + u16::from(*below) * far + 4) >> 3) as u8;
            *byte = mixed;
        }
    }

    /// The colors of the room behind the pixels of the line from `start` on.
    fn blurred(&self, start: usize) -> impl Iterator<Item = [u8; 3]> + '_ {
        self.line.wide[start..].iter().copied()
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
    blurred_with(
        picture,
        luma,
        matte,
        strength,
        &mut Scratch::default(),
        None,
    )
}

/// [`blurred`] in the memory of `scratch` and of `recycled`, a room nobody
/// needs.
#[must_use]
pub fn blurred_with(
    picture: &Rgb,
    luma: &[f32],
    matte: &Matte,
    strength: f32,
    scratch: &mut Scratch,
    recycled: Option<Room>,
) -> Room {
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
        let mut room = spare::plane(luma.len());
        room.extend(
            planes
                .map(|([slope, base], luma)| (1.0 - (slope * luma + base).clamp(0.0, 1.0)) + LEAST),
        );
        let small = stretched(&room, size, half);
        give(room);
        small
    } else {
        let mut room = spare::plane(half.0 * half.1);
        room.resize(half.0 * half.1, 1.0);
        room
    };
    let soften = |mut plane: Vec<f32>| {
        for _ in 0..3 {
            let softer = boxed(&plane, half, radius);
            give(std::mem::replace(&mut plane, softer));
        }
        plane
    };
    picture.resize_into(half, &mut scratch.half);
    let pixels = scratch.half.data.as_chunks::<3>().0;
    let channel = |n: usize| {
        let mut plane = spare::plane(pixels.len());
        plane.extend(
            pixels
                .iter()
                .zip(&room)
                .map(|(p, room)| f32::from(p[n]) * room),
        );
        soften(plane)
    };
    let colors = [channel(0), channel(1), channel(2)];
    let room = soften(room);
    let mut data = recycled.map_or_else(Vec::new, |room| room.data);
    data.clear();
    data.extend(room.iter().enumerate().map(|(n, room)| {
        let [red, green, blue] = [0, 1, 2].map(|channel| colors[channel][n] / room);
        [red, green, blue, 0.0]
    }));
    give(room);
    colors.into_iter().for_each(give);
    Room {
        width: half.0,
        height: half.1,
        data,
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

    #[test]
    fn a_room_out_of_focus_is_spread_as_smoothly_as_pixel_by_pixel() {
        // A slope each way: what is drawn is held against the exact value
        // between the four nearest pixels of the room.
        let (wide, high) = (16_usize, 9_usize);
        let cells = (0..wide * high).map(|n| [(n % wide) as f32 * 8.0, (n / wide) as f32 * 12.0]);
        let room = Room {
            width: wide,
            height: high,
            data: cells.map(|[red, green]| [red, green, 100.0, 0.0]).collect(),
        };
        let size = (160_usize, 88_usize);
        let mut rgba = vec![255_u8; size.0 * size.1 * 4];
        let all_room = Matte::nothing();
        let curve = curve(&Settings::default());
        compose(&mut rgba, size, &all_room, &curve, Back::Blurred(&room));
        let exact = |at: usize, to: usize, from: usize| {
            let place = (at as f32 + 0.5) * from as f32 / to as f32 - 0.5;
            place.clamp(0.0, (from - 1) as f32)
        };
        for (n, pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (n % size.0, n / size.0);
            let wanted = [
                exact(x, size.0, wide) * 8.0,
                exact(y, size.1, high) * 12.0,
                100.0,
            ];
            for (got, wanted) in pixel.iter().zip(wanted) {
                assert!(
                    (f32::from(*got) - wanted).abs() <= 2.0,
                    "{x} {y}: {pixel:?}"
                );
            }
        }
    }
}
