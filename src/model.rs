//! The model that finds the person, behind [`Segmenter`], and the one engine
//! there is for it: tract, which runs ONNX files on the processor.
//!
//! The plugin holds Google's Selfie Segmentation (`docs/MODELS.md`). A user who
//! wants another puts it in the data folder: `model.onnx`, and `model.json`,
//! which says how to talk to it.

use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use tract_onnx::prelude::*;

use crate::settings::{stamp, Stamp};
use crate::small::Rgb;
use crate::spare::{self, give};

/// The two files of a model.
pub const MODEL_FILE: &str = "model.onnx";
pub const DESCRIPTION_FILE: &str = "model.json";

/// Google's Selfie Segmentation, landscape, made an ONNX file by
/// `model/convert.py`.
const OWN_MODEL: &[u8] = include_bytes!("../model/selfie_segmenter_landscape.onnx");

/// How to talk to it.
const OWN_DESCRIPTION: Description = Description {
    input: InputDescription {
        layout: Layout::Nchw,
        width: 256,
        height: 144,
        multiple_of: None,
        mean: [0.0; 3],
        std: [1.0; 3],
    },
    output: OutputDescription {
        layout: Layout::Nchw,
        channel: 0,
        activation: Activation::None,
    },
};

/// Who made it and under which license: for the user to have with it.
pub const OWN_LICENSE: &str = include_str!("../model/LICENSE.txt");

/// The largest model read, in bytes.
const LARGEST: u64 = 256 * 1024 * 1024;

/// Finds a person in pictures. It is used by one thread, one picture at a
/// time.
pub trait Segmenter {
    /// The size of the pictures it takes, for one of the shape of `picture`
    /// and `long` pixels on its long side.
    fn input_size(&self, picture: (usize, usize), long: usize) -> (usize, usize);

    /// How much each pixel of `picture`, of a size it takes, is the person: 0
    /// to 1, and the size of that mask.
    fn segment(&mut self, picture: &Rgb) -> Result<Mask, String>;
}

/// What a model says of a picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

/// Why there is no model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoModel {
    /// Of the two files of a model of the user's, this one is not there.
    Missing(&'static str),
    /// One is there and cannot be used, and why.
    Unusable(String),
}

/// Where a model comes from.
pub trait ModelSource: Send + Sync {
    /// Changes when another model is there: one that failed is tried again.
    fn stamp(&self) -> (Stamp, Stamp);

    /// Load it. May take long: only the thread that runs it does this.
    fn load(&self) -> Result<Box<dyn Segmenter>, NoModel>;
}

/// The model the user put in the data folder, or the plugin's own without one.
#[derive(Debug)]
pub struct ModelFolder {
    folder: PathBuf,
}

impl ModelFolder {
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }
}

impl ModelSource for ModelFolder {
    fn stamp(&self) -> (Stamp, Stamp) {
        let of = |file| stamp(&self.folder.join(file));
        (of(MODEL_FILE), of(DESCRIPTION_FILE))
    }

    fn load(&self) -> Result<Box<dyn Segmenter>, NoModel> {
        let length = match self.stamp() {
            (None, None) => {
                let own = OnnxSegmenter::load(OWN_MODEL, OWN_DESCRIPTION);
                return Ok(Box::new(own.map_err(NoModel::Unusable)?));
            }
            (None, Some(_)) => return Err(NoModel::Missing(MODEL_FILE)),
            (Some(_), None) => return Err(NoModel::Missing(DESCRIPTION_FILE)),
            (Some((_, length)), Some(_)) => length,
        };
        if length > LARGEST {
            return Err(NoModel::Unusable(format!("{MODEL_FILE} is over 256 MiB")));
        }
        let failed = |file: &str, error: &dyn std::fmt::Display| {
            NoModel::Unusable(format!("{file}: {error}"))
        };
        let description = fs::read_to_string(self.folder.join(DESCRIPTION_FILE))
            .map_err(|error| failed(DESCRIPTION_FILE, &error))?;
        let description = serde_json::from_str::<Description>(&description)
            .map_err(|error| failed(DESCRIPTION_FILE, &error))?;
        let model =
            fs::read(self.folder.join(MODEL_FILE)).map_err(|error| failed(MODEL_FILE, &error))?;
        let loaded = OnnxSegmenter::load(&model, description);
        Ok(Box::new(
            loaded.map_err(|error| failed(MODEL_FILE, &error))?,
        ))
    }
}

/// The order of a picture's numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// A plane for each channel.
    Nchw,
    /// The channels of a pixel together.
    Nhwc,
}

/// What still has to be done to what the model says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Activation {
    /// Nothing: it is 0 to 1.
    None,
    Sigmoid,
    /// Two or more channels against each other.
    Softmax,
}

/// The input of a model.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputDescription {
    pub layout: Layout,
    pub width: usize,
    pub height: usize,
    /// For a model that takes any size whose sides are multiples of this;
    /// `width` and `height` are then left aside.
    #[serde(default)]
    pub multiple_of: Option<usize>,
    /// Taken away from each channel, 0 to 1, red first.
    pub mean: [f32; 3],
    /// Then each is divided by this.
    pub std: [f32; 3],
}

/// The output of a model.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputDescription {
    pub layout: Layout,
    /// The channel that says the person.
    pub channel: usize,
    pub activation: Activation,
}

/// `model.json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    pub input: InputDescription,
    pub output: OutputDescription,
}

/// The sides a model may take.
const SIDES: std::ops::RangeInclusive<usize> = 32..=2048;

impl Description {
    fn check(&self) -> Result<(), String> {
        let InputDescription {
            width,
            height,
            multiple_of,
            mean,
            std,
            ..
        } = &self.input;
        if ![width, height].iter().all(|side| SIDES.contains(side)) {
            return Err("the input is 32 to 2048 pixels on each side".into());
        }
        if multiple_of.is_some_and(|n| !(1..=256).contains(&n)) {
            return Err("multiple_of is 1 to 256".into());
        }
        let numbers = mean.iter().chain(std).all(|n| n.is_finite());
        if !numbers || std.contains(&0.0) {
            return Err("mean and std are numbers, and std is not 0".into());
        }
        Ok(())
    }
}

type Plan = Arc<TypedRunnableModel>;

/// An ONNX model run by tract, on the processor, by the thread that asks.
pub struct OnnxSegmenter {
    /// As read, to be made ready for another size; only for a model that
    /// takes any.
    model: Option<InferenceModel>,
    description: Description,
    ready: Option<((usize, usize), Plan)>,
}

impl OnnxSegmenter {
    /// Read `onnx` and make it ready.
    pub fn load(onnx: &[u8], description: Description) -> Result<Self, String> {
        description.check()?;
        let model = guarded(|| tract_onnx::onnx().model_for_read(&mut &*onnx))?;
        let mut loaded = Self {
            model: Some(model),
            description,
            ready: None,
        };
        if loaded.description.input.multiple_of.is_none() {
            let size = loaded.input_size((1, 1), 0);
            loaded.make_ready(size)?;
            loaded.model = None;
        }
        Ok(loaded)
    }

    /// Give the model its size and let tract simplify it for it.
    fn make_ready(&mut self, (width, height): (usize, usize)) -> Result<Plan, String> {
        if let Some((size, plan)) = &self.ready {
            if *size == (width, height) {
                return Ok(Arc::clone(plan));
            }
        }
        let model = self.model.clone().ok_or("the model has one size only")?;
        let shape = match self.description.input.layout {
            Layout::Nchw => [1, 3, height, width],
            Layout::Nhwc => [1, height, width, 3],
        };
        let plan = guarded(|| {
            model
                .with_input_fact(0, f32::fact(shape).into())?
                .into_optimized()?
                .into_runnable()
        })?;
        self.ready = Some(((width, height), Arc::clone(&plan)));
        Ok(plan)
    }

    fn input(&self, picture: &Rgb) -> TractResult<Tensor> {
        let InputDescription {
            layout, mean, std, ..
        } = &self.description.input;
        // The value of each byte in each channel: nothing to work out for
        // each pixel.
        let tables: [[f32; 256]; 3] = std::array::from_fn(|channel| {
            #[expect(clippy::cast_precision_loss, reason = "0 to 255")]
            std::array::from_fn(|n| (n as f32 / 255.0 - mean[channel]) / std[channel])
        });
        let pixels = picture.data.as_chunks::<3>().0;
        let (width, height) = (picture.width, picture.height);
        let numbers = picture.data.len();
        let mut data = spare::plane(numbers);
        let tensor = match layout {
            Layout::Nchw => {
                for (channel, table) in tables.iter().enumerate() {
                    data.extend(
                        pixels
                            .iter()
                            .map(|pixel| table[usize::from(pixel[channel])]),
                    );
                }
                Tensor::from_shape(&[1, 3, height, width], &data)
            }
            Layout::Nhwc => {
                for pixel in pixels {
                    data.extend((0..3).map(|n| tables[n][usize::from(pixel[n])]));
                }
                Tensor::from_shape(&[1, height, width, 3], &data)
            }
        };
        give(data);
        tensor
    }

    /// The mask in what the model said.
    fn mask(&self, shape: &[usize], data: &[f32]) -> Result<Mask, String> {
        let OutputDescription {
            layout,
            channel,
            activation,
        } = self.description.output;
        let unlike = || format!("the model's answer has the shape {shape:?}");
        // Sides of 1 at the start number the pictures.
        let mut inner = shape;
        while let [1, rest @ ..] = inner {
            if inner.len() <= 3 {
                break;
            }
            inner = rest;
        }
        let (channels, height, width) = match (inner, layout) {
            (&[height, width], _) => (1, height, width),
            (&[channels, height, width], Layout::Nchw)
            | (&[height, width, channels], Layout::Nhwc) => (channels, height, width),
            _ => return Err(unlike()),
        };
        let pixels = width * height;
        if channel >= channels || pixels == 0 || data.len() != pixels * channels {
            return Err(unlike());
        }
        let at = |pixel: usize, channel: usize| match layout {
            Layout::Nchw => data[channel * pixels + pixel],
            Layout::Nhwc => data[pixel * channels + channel],
        };
        let value = |pixel: usize| {
            let own = at(pixel, channel);
            let value = match activation {
                Activation::None => own,
                Activation::Sigmoid => 1.0 / (1.0 + (-own).exp()),
                Activation::Softmax => {
                    let all = (0..channels).map(|other| (at(pixel, other) - own).exp());
                    1.0 / all.sum::<f32>()
                }
            };
            // A number that is not one is no person.
            if value.is_nan() {
                0.0
            } else {
                value.clamp(0.0, 1.0)
            }
        };
        let mut mask = spare::plane(pixels);
        mask.extend((0..pixels).map(value));
        Ok(Mask {
            width,
            height,
            data: mask,
        })
    }
}

impl Segmenter for OnnxSegmenter {
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "sides of small pictures"
    )]
    fn input_size(&self, picture: (usize, usize), long: usize) -> (usize, usize) {
        let input = &self.description.input;
        let Some(multiple) = input.multiple_of else {
            return (input.width, input.height);
        };
        let scale = long as f32 / picture.0.max(picture.1).max(1) as f32;
        let side = |side: usize| {
            let steps = (side as f32 * scale / multiple as f32).round() as usize;
            (steps.max(1) * multiple).clamp(*SIDES.start(), *SIDES.end())
        };
        (side(picture.0), side(picture.1))
    }

    fn segment(&mut self, picture: &Rgb) -> Result<Mask, String> {
        let plan = self.make_ready((picture.width, picture.height))?;
        let said = guarded(|| plan.run(tvec!(self.input(picture)?.into())))?;
        let said = said.first().ok_or("the model says nothing")?;
        let numbers = guarded(|| said.cast_to::<f32>())?;
        let plain = guarded(|| numbers.try_as_plain_ram())?;
        let numbers = guarded(|| plain.as_slice::<f32>())?;
        self.mask(said.shape(), numbers)
    }
}

/// A file from elsewhere must not take the plugin down: what goes wrong in
/// the engine, a panic included, is a reason to tell.
fn guarded<T>(work: impl FnOnce() -> TractResult<T>) -> Result<T, String> {
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(done) => done.map_err(|error| error.root_cause().to_string()),
        Err(_) => Err("the engine cannot run this model".into()),
    }
}
