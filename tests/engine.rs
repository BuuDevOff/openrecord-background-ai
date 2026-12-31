//! The engine of the plugin, tract: with the plugin's own model, held against
//! what Google's runtime says of the same pictures, and with a tiny one made
//! here.

mod common;
#[path = "common/tiny_model.rs"]
mod tiny_model;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use background_ai::filter::{Done, Filter, Notice};
use background_ai::model::{Mask, ModelFolder, ModelSource, NoModel, OnnxSegmenter, Segmenter};
use background_ai::settings::{Background, Settings, Stamp};
use background_ai::small::Rgb;
use common::{at, scene, PERSON};

const SIZE: (usize, usize) = (640, 360);

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("or-bg-engine-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn write(&self, name: &str, data: impl AsRef<[u8]>) {
        std::fs::write(self.0.join(name), data).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The model of a folder, which counts the times it is freed.
struct Watched {
    folder: ModelFolder,
    freed: Arc<AtomicUsize>,
}

impl ModelSource for Watched {
    fn stamp(&self) -> (Stamp, Stamp) {
        self.folder.stamp()
    }

    fn load(&self) -> Result<Box<dyn Segmenter>, NoModel> {
        let model = self.folder.load()?;
        let freed = Arc::clone(&self.freed);
        Ok(Box::new(Loaded { model, freed }))
    }
}

/// The model of the plugin, and what counts when it goes.
struct Loaded {
    model: Box<dyn Segmenter>,
    freed: Arc<AtomicUsize>,
}

impl Segmenter for Loaded {
    fn input_size(&self, picture: (usize, usize), long: usize) -> (usize, usize) {
        self.model.input_size(picture, long)
    }

    fn segment(&mut self, picture: &Rgb) -> Result<Mask, String> {
        self.model.segment(picture)
    }
}

impl Drop for Loaded {
    fn drop(&mut self) {
        self.freed.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn a_real_onnx_file_is_loaded_run_and_unloaded() {
    let folder = Folder::new("whole");
    folder.write("model.onnx", tiny_model::onnx(192, 192, false));
    folder.write("model.json", tiny_model::description(192, 192, false));
    let freed = Arc::new(AtomicUsize::new(0));
    let model = Arc::new(Watched {
        folder: ModelFolder::new(folder.0.clone()),
        freed: Arc::clone(&freed),
    });
    let settings = Settings {
        background: Background::Color,
        color: [1, 2, 3],
        ..Settings::default()
    };
    let mut filter = Filter::new(&folder.0, model, settings);
    let mut picture = scene(SIZE, (0.3, 0.5));
    assert_eq!(
        filter.filter(0, 1, SIZE, &mut picture),
        Done::Filtered,
        "{:?}",
        filter.notices()
    );
    assert_eq!(at(&picture, SIZE.0, 192, 180), PERSON);
    assert_eq!(at(&picture, SIZE.0, 600, 180), [1, 2, 3, 255]);
    assert_eq!(freed.load(Ordering::SeqCst), 0);
    filter.end(0);
    let deadline = Instant::now() + Duration::from_secs(20);
    while freed.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "the model was not freed");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_model_of_any_size_is_given_the_shape_of_the_picture() {
    let onnx = tiny_model::onnx(0, 0, true);
    let description = serde_json::from_str(&tiny_model::description(256, 256, true)).unwrap();
    let mut model = OnnxSegmenter::load(&onnx, description).unwrap();
    for (picture, long, wanted) in [
        ((1920, 1080), 256, (256, 144)),
        ((1080, 1920), 256, (144, 256)),
        ((1920, 1080), 500, (496, 288)),
    ] {
        let size = model.input_size(picture, long);
        assert_eq!(size, wanted);
        let small = Rgb::shrunk(&scene(SIZE, (0.5, 0.5)), SIZE, size);
        let mask = model.segment(&small).unwrap();
        assert_eq!((mask.width, mask.height), size);
        let middle = mask.data[size.1 / 2 * size.0 + size.0 / 2];
        assert!(middle > 0.95 && mask.data[0] < 0.05, "{middle}");
    }
}

#[test]
fn half_a_model_or_a_wrong_one_says_so() {
    let folder = Folder::new("wrong");
    let model = ModelFolder::new(folder.0.clone());
    let why = || model.load().err().unwrap();
    assert!(model.load().is_ok(), "the plugin has its own");
    folder.write("model.json", "{}");
    assert_eq!(why(), NoModel::Missing("model.onnx"));
    std::fs::remove_file(folder.0.join("model.json")).unwrap();
    folder.write("model.onnx", b"not a model at all");
    assert_eq!(why(), NoModel::Missing("model.json"));
    folder.write("model.json", "{}");
    assert!(matches!(why(), NoModel::Unusable(why) if why.starts_with("model.json")));
    folder.write("model.json", tiny_model::description(192, 192, false));
    assert!(matches!(why(), NoModel::Unusable(why) if why.starts_with("model.onnx")));
    // Its channels are not where the description says.
    folder.write("model.onnx", tiny_model::onnx(192, 192, false));
    let turned = tiny_model::description(192, 192, false).replace("nchw", "nhwc");
    folder.write("model.json", turned);
    assert!(matches!(why(), NoModel::Unusable(_)));
    folder.write("model.json", tiny_model::description(8, 9000, false));
    assert!(matches!(why(), NoModel::Unusable(why) if why.contains("32 to 2048")));
}

#[test]
fn a_model_mended_later_is_found() {
    let folder = Folder::new("later");
    let model = Arc::new(ModelFolder::new(folder.0.clone()));
    let mut filter = Filter::new(&folder.0, model, Settings::default());
    folder.write("model.onnx", b"half a model");
    let mut one = |time| filter_one(&mut filter, time);
    let (done, notices) = one(1);
    assert_eq!(done, Done::Untouched);
    assert!(matches!(
        notices[..],
        [Notice::NoModel(NoModel::Missing(_))]
    ));
    assert_eq!(one(2), (Done::Untouched, vec![]));
    folder.write("model.onnx", tiny_model::onnx(192, 192, false));
    folder.write("model.json", tiny_model::description(192, 192, false));
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut time = 3;
    while one(time).0 != Done::Filtered {
        time += 1;
        assert!(Instant::now() < deadline, "the model was not found");
    }
}

fn filter_one(filter: &mut Filter, time: u64) -> (Done, Vec<Notice>) {
    filter.look();
    let mut picture = scene(SIZE, (0.5, 0.5));
    let done = filter.filter(0, time * 40_000, SIZE, &mut picture);
    if done == Done::Untouched {
        assert_eq!(picture, scene(SIZE, (0.5, 0.5)));
    }
    (done, filter.notices())
}

/// `model/reference.py` asked MediaPipe what the original file says of these
/// pictures: a drawing of a person, plain shapes, and colors.
#[test]
fn the_model_says_what_the_original_does_in_googles_runtime() {
    let folder = Folder::new("own");
    let mut model = ModelFolder::new(folder.0.clone()).load().unwrap();
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference");
    let mut seen = 0;
    for entry in std::fs::read_dir(reference).unwrap() {
        let file = entry.unwrap().path();
        let name = file.file_stem().unwrap().to_str().unwrap();
        let Some(name) = name.strip_suffix("-mask") else {
            continue;
        };
        let picture = image::open(file.with_file_name(format!("{name}.png"))).unwrap();
        let picture = picture.into_rgb8();
        let size = (picture.width() as usize, picture.height() as usize);
        assert_eq!(size, model.input_size((1920, 1080), 384));
        let picture = Rgb {
            width: size.0,
            height: size.1,
            data: picture.into_raw(),
        };
        let said = model.segment(&picture).unwrap();
        assert_eq!((said.width, said.height), size);
        let wanted = image::open(&file).unwrap().into_luma16().into_raw();
        let off = said.data.iter().zip(&wanted);
        let off: Vec<f32> = off
            .map(|(said, wanted)| (said - f32::from(*wanted) / 65_535.0).abs())
            .collect();
        let most = off.iter().copied().fold(0.0, f32::max);
        let mean = off.iter().sum::<f32>() / off.len() as f32;
        println!("{name}: off by {mean:.6} on average, {most:.6} at most");
        assert!(mean < 0.001 && most < 0.02, "{name}: {mean}, {most}");
        seen += 1;
    }
    assert!(seen >= 3);
}
