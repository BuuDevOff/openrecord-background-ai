//! The engine of the plugin, tract, with a tiny ONNX model made here.

mod common;
#[path = "common/tiny_model.rs"]
mod tiny_model;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use background_ai::filter::{Done, Filter, Notice};
use background_ai::model::{ModelFolder, ModelSource, NoModel, OnnxSegmenter, Segmenter};
use background_ai::settings::{Background, Settings};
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

#[test]
fn a_real_onnx_file_is_loaded_run_and_unloaded() {
    let folder = Folder::new("whole");
    folder.write("model.onnx", tiny_model::onnx(192, 192, false));
    folder.write("model.json", tiny_model::description(192, 192, false));
    let model = Arc::new(ModelFolder::new(folder.0.clone()));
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
    filter.end(0);
    assert!(!filter.works());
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
fn a_folder_without_a_model_or_with_a_wrong_one_says_so() {
    let folder = Folder::new("wrong");
    let model = ModelFolder::new(folder.0.clone());
    let why = || model.load().err().unwrap();
    assert_eq!(why(), NoModel::Missing);
    folder.write("model.onnx", b"not a model at all");
    assert_eq!(why(), NoModel::Missing, "without its description");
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
fn a_model_put_there_later_is_found() {
    let folder = Folder::new("later");
    let model = Arc::new(ModelFolder::new(folder.0.clone()));
    let mut filter = Filter::new(&folder.0, model, Settings::default());
    let mut one = |time| filter_one(&mut filter, time);
    assert_eq!(
        one(1),
        (Done::Untouched, vec![Notice::NoModel(NoModel::Missing)])
    );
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
