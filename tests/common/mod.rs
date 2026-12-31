//! What the tests share: a segmenter made up for them, which is not a model
//! and is never part of the plugin, and pictures to give it.
#![allow(dead_code, reason = "each test file uses a part of it")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use background_ai::model::{Mask, ModelSource, NoModel, Segmenter};
use background_ai::settings::Stamp;
use background_ai::small::Rgb;

/// The person of the test pictures is orange, the room is gray-blue.
pub const PERSON: [u8; 4] = [230, 120, 30, 255];
pub const ROOM: [u8; 4] = [70, 80, 110, 255];

/// What the test segmenter did.
#[derive(Debug, Default)]
pub struct Counts {
    pub loaded: AtomicUsize,
    pub freed: AtomicUsize,
    pub runs: AtomicUsize,
    pub inputs: Mutex<Vec<(usize, usize)>>,
}

impl Counts {
    pub fn runs(&self) -> usize {
        self.runs.load(Ordering::SeqCst)
    }

    pub fn alive(&self) -> usize {
        self.loaded.load(Ordering::SeqCst) - self.freed.load(Ordering::SeqCst)
    }
}

/// Finds what is orange, at a small size, as a model would find a person.
pub struct Synthetic {
    pub counts: Arc<Counts>,
    pub takes: Duration,
    pub loads_for: Duration,
    /// How far the mask trembles from one run to the next.
    pub trembles: f32,
    pub fails: bool,
}

impl Synthetic {
    pub fn new() -> (Arc<Self>, Arc<Counts>) {
        let counts = Arc::new(Counts::default());
        (Arc::new(Self::with(&counts)), counts)
    }

    pub fn with(counts: &Arc<Counts>) -> Self {
        Self {
            counts: Arc::clone(counts),
            takes: Duration::ZERO,
            loads_for: Duration::ZERO,
            trembles: 0.0,
            fails: false,
        }
    }
}

impl ModelSource for Synthetic {
    fn stamp(&self) -> (Stamp, Stamp) {
        (None, None)
    }

    fn load(&self) -> Result<Box<dyn Segmenter>, NoModel> {
        std::thread::sleep(self.loads_for);
        self.counts.loaded.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Running {
            counts: Arc::clone(&self.counts),
            takes: self.takes,
            trembles: self.trembles,
            fails: self.fails,
        }))
    }
}

struct Running {
    counts: Arc<Counts>,
    takes: Duration,
    trembles: f32,
    fails: bool,
}

impl Segmenter for Running {
    fn input_size(&self, picture: (usize, usize), long: usize) -> (usize, usize) {
        background_ai::small::fitted(picture, long / 2)
    }

    fn segment(&mut self, picture: &Rgb) -> Result<Mask, String> {
        let run = self.counts.runs.fetch_add(1, Ordering::SeqCst);
        let size = (picture.width, picture.height);
        self.counts.inputs.lock().unwrap().push(size);
        std::thread::sleep(self.takes);
        if self.fails {
            return Err("made to fail".into());
        }
        let off = if run.is_multiple_of(2) {
            0.0
        } else {
            self.trembles
        };
        let pixels = picture.data.as_chunks::<3>().0;
        let orange = |&[red, _, blue]: &[u8; 3]| {
            let orange = (f32::from(red) - f32::from(blue)) / 200.0;
            (orange.clamp(0.0, 1.0) - off).max(0.0)
        };
        Ok(Mask {
            width: picture.width,
            height: picture.height,
            data: pixels.iter().map(orange).collect(),
        })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.counts.freed.fetch_add(1, Ordering::SeqCst);
    }
}

/// The room with a person as a disc whose center is at `x`, `y`, parts of the
/// picture.
pub fn scene((width, height): (usize, usize), (x, y): (f32, f32)) -> Vec<u8> {
    let (cx, cy) = (x * width as f32, y * height as f32);
    let radius = width.min(height) as f32 / 4.0;
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        for column in 0..width {
            let away = (column as f32 - cx).hypot(row as f32 - cy);
            rgba.extend(if away < radius { PERSON } else { ROOM });
        }
    }
    rgba
}

pub fn at(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    rgba[(y * width + x) * 4..][..4].try_into().unwrap()
}
