//! What the plugin costs, without a model: run by hand, in a release build.
//!
//! cargo test --release --test speed -- --ignored --nocapture

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use background_ai::filter::Filter;
use background_ai::refine::Matte;
use background_ai::settings::{Background, Mode, Settings};
use background_ai::small::{fitted, stretched, Rgb};
use background_ai::steady::Steady;
use common::{scene, Synthetic};

const PICTURES: usize = 300;

/// The median and the 99th percentile, in milliseconds.
fn figures(mut times: Vec<Duration>) -> (f64, f64) {
    times.sort();
    let at = |part: usize| times[(times.len() - 1) * part / 100].as_secs_f64() * 1e3;
    (at(50), at(99))
}

/// A person who moves, with some noise as a camera has.
fn moving(size: (usize, usize)) -> Vec<Vec<u8>> {
    (0..10)
        .map(|n| {
            let mut picture = scene(size, (0.35 + 0.02 * n as f32, 0.5));
            for (at, byte) in picture.iter_mut().enumerate() {
                if at % 4 != 3 {
                    *byte = byte.wrapping_add((at.wrapping_mul(2_654_435_761) >> 28) as u8 & 3);
                }
            }
            picture
        })
        .collect()
}

#[test]
#[ignore = "measures, checks nothing"]
fn the_time_a_picture_takes() {
    let folder = std::env::temp_dir().join(format!("or-bg-speed-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    image::RgbImage::from_pixel(1920, 1080, image::Rgb([200, 10, 200]))
        .save(folder.join("beach.png"))
        .unwrap();
    for size in [(1280, 720), (1920, 1080)] {
        let pictures = moving(size);
        for mode in [Mode::Performance, Mode::Balanced, Mode::Quality] {
            for background in [
                Background::Transparent,
                Background::Color,
                Background::Picture,
                Background::Blur,
            ] {
                let name = format!("{size:?} {mode:?} {background:?}");
                let settings = Settings {
                    background,
                    mode,
                    picture: "beach.png".into(),
                    ..Settings::default()
                };
                let mut filter = Filter::new(Path::new(&folder), Synthetic::new().0, settings);
                let mut times = Vec::new();
                for n in 0..PICTURES {
                    let mut picture = pictures[n % pictures.len()].clone();
                    let start = Instant::now();
                    filter.filter(0, n as u64 * 16_667 + 1, size, &mut picture);
                    // The first ones load and wait.
                    if n >= 10 {
                        times.push(start.elapsed());
                    }
                }
                let (median, high) = figures(times);
                println!("{name:46} median {median:6.2} ms, 99th {high:6.2} ms");
            }
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
    // What the thread of the model does around the model.
    for mode in [Mode::Performance, Mode::Balanced, Mode::Quality] {
        let size = (1920, 1080);
        let to = fitted(size, mode.long_side());
        let small = Rgb::shrunk(&scene(size, (0.5, 0.5)), size, to);
        let mut steady = Steady::default();
        let mut times = Vec::new();
        for n in 0..PICTURES {
            let start = Instant::now();
            let input = small.resized((192, 192));
            let said: Vec<f32> = input.luma();
            let mut mask = stretched(&said, (192, 192), to);
            let luma = small.luma();
            steady.take(&mut mask, &luma, to, n as u64 * 33_333, 0.5);
            std::hint::black_box(Matte::fitted(&mask, &small, &luma, 3, true));
            times.push(start.elapsed());
        }
        let (median, high) = figures(times);
        println!("around the model, {mode:?}: median {median:.2} ms, 99th {high:.2} ms");
    }
}
