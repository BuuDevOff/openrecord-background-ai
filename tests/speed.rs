//! What the plugin costs with its own model: run by hand, in a release build.
//!
//! cargo test --release --test speed -- --ignored --nocapture --test-threads 1

#[cfg(windows)]
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use background_ai::filter::Filter;
use background_ai::model::{ModelFolder, ModelSource};
use background_ai::settings::{Background, Mode, Settings};
use background_ai::small::Rgb;
#[cfg(windows)]
use openrecord_plugin_kit::protocol::{
    read_frame, write_frame, write_frame_with, HostMessage, PluginMessage,
};

/// The time between two pictures of a camera at 60 pictures a second.
const FRAME: Duration = Duration::from_micros(16_667);

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let name = format!("or-bg-speed-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        image::RgbImage::from_pixel(1920, 1080, image::Rgb([200, 10, 200]))
            .save(folder.join("beach.png"))
            .unwrap();
        Self(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The median and the 99th percentile, in milliseconds.
fn figures(mut times: Vec<Duration>) -> String {
    times.sort();
    let at = |part: usize| times[(times.len() - 1) * part / 100].as_secs_f64() * 1e3;
    format!("median {:6.2} ms, 99th {:6.2} ms", at(50), at(99))
}

/// The drawn person of the listing, who moves, with noise as a camera has.
fn moving((width, height): (usize, usize)) -> Vec<Vec<u8>> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference/drawn.png");
    let drawn = image::open(file).unwrap();
    let kind = image::imageops::FilterType::Triangle;
    let drawn = drawn.resize_exact(width as u32, height as u32, kind);
    let drawn = drawn.into_rgba8().into_raw();
    (0..12)
        .map(|n: usize| {
            let mut picture = drawn.clone();
            let step = n.min(12 - n) * width / 160;
            for line in picture.chunks_exact_mut(width * 4) {
                line.rotate_right(step * 4);
            }
            for (at, byte) in picture.iter_mut().enumerate() {
                if at % 4 != 3 {
                    let noise = ((at + n * 7919).wrapping_mul(2_654_435_761) >> 28) as u8 & 3;
                    *byte = byte.saturating_add(noise);
                }
            }
            picture
        })
        .collect()
}

#[test]
#[ignore = "measures, checks nothing"]
fn the_time_a_picture_takes() {
    let scratch = Scratch::new("pictures");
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
                let model = Arc::new(ModelFolder::new(scratch.0.clone()));
                let mut filter = Filter::new(&scratch.0, model, settings);
                let mut times = Vec::new();
                let began = Instant::now();
                for n in 0..190 {
                    let mut picture = pictures[n % pictures.len()].clone();
                    let start = Instant::now();
                    let time = began.elapsed().as_micros() as u64 + 1;
                    filter.filter(0, time, size, &mut picture);
                    // The first ones load the model and wait for it.
                    if n >= 10 {
                        times.push(start.elapsed());
                    }
                    std::thread::sleep(FRAME.saturating_sub(start.elapsed()));
                }
                println!("{name:46} {}", figures(times));
            }
        }
    }
}

#[test]
#[ignore = "measures, checks nothing"]
fn the_time_of_the_model() {
    let scratch = Scratch::new("model");
    let model = ModelFolder::new(scratch.0.clone());
    let mut loads = Vec::new();
    let mut frees = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        let loaded = model.load().ok().unwrap();
        loads.push(start.elapsed());
        let start = Instant::now();
        drop(loaded);
        frees.push(start.elapsed());
    }
    println!("loading:   {}", figures(loads));
    println!("unloading: {}", figures(frees));
    let mut loaded = model.load().ok().unwrap();
    let picture = Rgb::shrunk(&moving((1280, 720))[0], (1280, 720), (256, 144));
    let mut times = Vec::new();
    for _ in 0..300 {
        let start = Instant::now();
        std::hint::black_box(loaded.segment(&picture).unwrap());
        times.push(start.elapsed());
    }
    println!("one mask:  {}", figures(times));
}

/// The memory and the processor time of the program itself, in the hands of a
/// host that has a camera at 30 pictures a second. Windows only.
#[test]
#[ignore = "measures, checks nothing"]
#[cfg(windows)]
fn the_memory_of_the_program() {
    const SIZE: (usize, usize) = (1920, 1080);
    let pictures = moving(SIZE);
    for mode in ["performance", "balanced", "quality"] {
        let scratch = Scratch::new(mode);
        let settings = format!(r#"{{"mode": "{mode}"}}"#);
        std::fs::write(scratch.0.join("settings.json"), settings).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_background-ai"))
            .current_dir(&scratch.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (mut input, mut output) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let hello = HostMessage::Hello {
            protocol: 1,
            host_api: "0.1.3".into(),
            plugin_id: "studio.openrecord.background-ai".into(),
            granted: vec!["video-filter".into(), "notify".into()],
        };
        write_frame(&mut input, &hello).unwrap();
        let _: Option<PluginMessage> = read_frame(&mut output).unwrap();
        let usage = |when: &str| {
            let script = format!(
                "$p = Get-Process -Id {}; '{{0:N1}} MB private, {{1:N1}} MB in use, {{2:N2}} s of \
                 processor' -f ($p.PrivateMemorySize64/1MB), ($p.WorkingSet64/1MB), $p.CPU",
                child.id()
            );
            let said = Command::new("powershell")
                .args(["-NoProfile", "-Command", &script])
                .output()
                .unwrap();
            println!(
                "{mode}, {when}: {}",
                String::from_utf8_lossy(&said.stdout).trim()
            );
        };
        usage("before a source");
        let mut back = Vec::new();
        let mut times = Vec::new();
        let began = Instant::now();
        for n in 1..=300_u64 {
            let picture = &pictures[n as usize % pictures.len()];
            let message = HostMessage::FilterFrame {
                seq: n,
                instance: 1,
                time_us: began.elapsed().as_micros() as u64 + 1,
                width: SIZE.0 as u32,
                height: SIZE.1 as u32,
                bytes: picture.len() as u32,
            };
            let start = Instant::now();
            write_frame_with(&mut input, &message, picture).unwrap();
            let _: Option<PluginMessage> = read_frame(&mut output).unwrap();
            back.resize(picture.len(), 0);
            output.read_exact(&mut back).unwrap();
            if n > 10 {
                times.push(start.elapsed());
            }
            std::thread::sleep((FRAME * 2).saturating_sub(start.elapsed()));
        }
        println!("{mode}, there and back: {}", figures(times));
        usage("after 10 seconds at 1920 x 1080, blur");
        write_frame(&mut input, &HostMessage::EndFilter { instance: 1 }).unwrap();
        input.flush().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        usage("once the source is gone");
        drop(input);
        child.wait().unwrap();
    }
}
