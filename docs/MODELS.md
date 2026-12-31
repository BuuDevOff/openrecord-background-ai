# Which model

The plugin holds **MediaPipe Selfie Segmentation, landscape, by Google**, under the
Apache License 2.0. This page says what was chosen from, how the file was made and
checked, and how to put another model in its place.

## The model of the plugin

| | |
|---|---|
| Original | [`selfie_segmenter_landscape.tflite`](https://storage.googleapis.com/mediapipe-models/image_segmenter/selfie_segmenter_landscape/float16/latest/selfie_segmenter_landscape.tflite), from Google's storage, 2026-12-31 |
| Size | 250,177 bytes |
| SHA-256 | `490e9ea734313e0de10fa0cd9e3c6133e36ea4db2b7a49bde9ef019f72796b8e` |
| In the plugin | `model/selfie_segmenter_landscape.onnx`, 231,626 bytes |
| SHA-256 | `de1d3679fdd3aeb6bcdbda7d7e56285e9f2becddaa46a4e34c4222bbe743196f` |
| Input | 256 x 144, red, green and blue from 0 to 1 |
| Output | how much each pixel is the person, 0 to 1 |

**Converted.** `tract-tflite`, the reader of the engine's authors, does not know the
last layer: it is an operation of MediaPipe's own, `Convolution2DTransposeBias`.
[`model/convert.py`](../model/convert.py) writes the same graph as ONNX, where that
layer is a plain `ConvTranspose`. The weights are the same numbers, in 16 bits.

**Checked.** [`model/reference.py`](../model/reference.py) asks MediaPipe 1.5.0,
Google's own runtime, what the original says of a picture. The plugin's engine is
held against it by a test, on the three pictures of `tests/reference`: a drawn
person, plain shapes and random colors. No picture of a real person was used.

| Picture | Mean difference, of 1 | Largest |
|---|---|---|
| a drawn person | 0.000001 | 0.000124 |
| plain shapes | under 0.000001 | 0.000013 |
| random colors | under 0.000001 | 0.000008 |

On 2026-12-31, Google's storage gave for the original a length of 250,177 bytes and
the MD5 `880c84cde97f80aa20d1b09d09c20113`, which are those of the file converted;
`model/convert.py` run again on it gave the same ONNX file, byte for byte, and
`model/reference.py` the same three masks.

This says that the conversion is right. It says nothing of the quality on real
people, which was not judged: that is for whoever uses the plugin to see with
their own camera.

The scripts ran in a Python 3.12 environment made for them, outside this
repository. Nothing of it is in the plugin. What their packages say of their
licenses:

| Script | Packages | Licenses |
|---|---|---|
| `convert.py` | numpy 2.6.0, tflite 2.18.0, flatbuffers, onnx 1.24.0, protobuf, ml_dtypes | BSD-3-Clause (numpy, with parts under 0BSD, MIT and CC0-1.0; protobuf), Apache-2.0 (the others) |
| `reference.py` | mediapipe 1.5.0 and Pillow 13.0.0, and what mediapipe brings | Apache-2.0 (mediapipe, absl-py, ai-edge-litert, opencv-contrib-python), MIT-CMU (Pillow), and outside MIT, Apache and BSD: certifi (MPL-2.0), tqdm (MPL-2.0 and MIT), matplotlib (Python Software Foundation), typing_extensions (PSF-2.0) |

So the conversion needs only packages under BSD and Apache licenses. The check
against Google's runtime needs MediaPipe, which does not come without the last four.

## What it was chosen from

What follows was found on public pages on 2026-12-31. The other models were not
downloaded nor tried. "Not found" means that the pages read do not say it.

### Models that may be redistributed

| Model | Author | License of the weights | File | Input | Speed its source gives |
|---|---|---|---|---|---|
| Selfie Segmentation, landscape | Google (MediaPipe) | Apache-2.0 [2] | 250 KB TFLite [2]; size of an ONNX conversion [3]: not found | 256 x 144 | 34.19 ms on the processor of a Pixel 6 [4] |
| Selfie Segmentation, square | Google (MediaPipe) | Apache-2.0 [1] | 249 KB TFLite [1]; 462 KB ONNX, 251 KB in 16 bits [5] | 256 x 256 | 33.46 ms on the processor of a Pixel 6 [4] |
| PP-HumanSeg, as OpenCV Zoo ships it | Baidu (PaddlePaddle), converted by OpenCV | Apache-2.0, "all files in this directory" [6] | 6.16 MB ONNX [7] | 192 x 192 [8] | not found for this file |
| MODNet, portrait matting | Zhanghan Ke and others | Apache-2.0, "the code, models, and demos" [10] | 25.9 MB ONNX, 13 MB in 16 bits [11] | short side 512, sides multiples of 32 [12] | only words ("real-time"), no figure [10] |
| BiRefNet lite | Peng Zheng and others | MIT [13] | 224 MB ONNX, 115 MB in 16 bits [14] | 1024 x 1024 | 93.8 ms for the Swin-T model as ONNX, on an A100 card [13] |

Source [1] is the card of the square model as Google's ML Kit has it. The license
of the landscape one is what its page [2] quotes from Google's own card.

Limits their authors give:

- **Selfie Segmentation.** Out of scope: people more than 4 metres away, several
  people at different scales, surveillance and identity recognition, decisions
  that a life depends on. Thin parts such as fingers may be missed. Google says
  the pictures it was trained on include consented ones of the users of an AR
  application [1].
- **PP-HumanSeg.** The 8-bit version of OpenCV Zoo loses most of its accuracy
  (mean IoU 0.36 against 0.92) [6]: do not take that one. The terms of its
  training pictures (PP-HumanSeg14K) were not found.
- **BiRefNet.** Its author says that some of the training pictures are for
  research only, and that he does not think this binds who uses the weights; he
  adds that this is no legal advice [13]. It is made for single pictures, not for
  a camera.

### Not to be used, or not clear enough

| Model | Why |
|---|---|
| Robust Video Matting | GPL-3.0 [15] |
| RMBG-2.0 (BRIA) | CC BY-NC 4.0: not for commercial use without a contract [16] |
| The files Qualcomm made from Selfie Segmentation | the original is Apache-2.0, their files have a license of Qualcomm's own [17] |
| PP-HumanSegV2-Lite, portrait (Baidu) | its page gives no license for the weights [9]. To be looked at again if one is found: 5.4 MB, 256 x 144, 15.86 ms on one thread of a Snapdragon 855 |
| BEN2 | tagged MIT, but its page sends commercial users to the sales department [18]: not clear enough |

### Why this one

The license of its weights is written by its makers, it is the smallest by far, and
it was made for one person in front of a wide camera. The plugin fits the mask to
the edges of the full picture afterwards, which suits a small mask. The next one to
try is PP-HumanSeg of OpenCV Zoo.

## The engine

| Engine | License | Runs | Why, or why not |
|---|---|---|---|
| **tract** 0.23 [19] | MIT or Apache-2.0 | on the processor | **Chosen.** Reads ONNX while the plugin runs, builds from crates.io, downloads nothing. |
| candle | MIT or Apache-2.0 [24] | processor, NVIDIA cards [24] | Its ONNX part needs `protoc` installed on the computer that builds [20]. |
| burn | MIT or Apache-2.0 [25] | processor, and the cards of NVIDIA, AMD, Intel and Apple [25] | Turns an ONNX file into Rust code when the program is built [21]. Good once a model is chosen, but it cannot read a file the user puts there. |
| ONNX Runtime, by `ort` | MIT [26]; `ort` is MIT or Apache-2.0 [27] | processor, and on Windows any card with DirectX 12 through DirectML, which gets no new features any more [28] | By default it **downloads a built library** (`download-binaries` [22]), which this plugin avoids. `load-dynamic` takes a library put beside the program instead, which would have to be downloaded and packed all the same. |

The license of every crate the plugin is built from was read with `cargo tree`,
tract's and the others': MIT, Apache-2.0, Zlib and Unicode, or a choice that holds
one of them.

The engine stands behind the trait `Segmenter` in `src/model.rs`: another one is
one more `impl`.

The figures of the README are those of the processor. For a larger model, the next
step would be burn on the graphics card, or ONNX Runtime.

## model.json

It says how to talk to a model that the user puts in the data folder. This one is written from the pages above for
PP-HumanSeg [8]. It was not tried, and the page does not say whether its two
classes are already between 0 and 1.

```json
{
  "input": {
    "layout": "nchw", "width": 192, "height": 192,
    "mean": [0.5, 0.5, 0.5], "std": [0.5, 0.5, 0.5]
  },
  "output": { "layout": "nchw", "channel": 1, "activation": "softmax" }
}
```

| Field | What it is |
|---|---|
| `layout` | `nchw`: a plane for each channel. `nhwc`: the channels of a pixel together |
| `width`, `height` | the size of the input, 32 to 2048 |
| `multiple_of` | optional: the model takes any size whose sides are multiples of this. The mode or `inference-size` then chooses it |
| `mean`, `std` | each channel, red first and from 0 to 1, less `mean`, over `std` |
| `channel` | which channel of the answer is the person, from 0 |
| `activation` | `none` when the answer is 0 to 1, or `sigmoid`, or `softmax` |

## Sources

1. [Model card of Google, PDF](https://developers.google.com/static/ml-kit/images/vision/selfie-segmentation/selfie-model-card.pdf)
2. [The landscape model, LiteRT Community](https://huggingface.co/litert-community/MediaPipe-ImageSegmenter-Selfie-Landscape)
3. [The landscape model as ONNX, ONNX Community](https://huggingface.co/onnx-community/mediapipe_selfie_segmentation_landscape)
4. [Image segmentation guide of MediaPipe](https://developers.google.com/edge/mediapipe/solutions/vision/image_segmenter)
5. [The square model as ONNX, ONNX Community](https://huggingface.co/onnx-community/mediapipe_selfie_segmentation/tree/main/onnx)
6. [PP-HumanSeg in OpenCV Zoo](https://github.com/opencv/opencv_zoo/tree/main/models/human_segmentation_pphumanseg)
7. [Its files](https://huggingface.co/opencv/human_segmentation_pphumanseg/tree/main)
8. [How OpenCV Zoo talks to it](https://raw.githubusercontent.com/opencv/opencv_zoo/main/models/human_segmentation_pphumanseg/pphumanseg.py)
9. [PP-HumanSeg in PaddleSeg](https://github.com/PaddlePaddle/PaddleSeg/blob/release/2.9/contrib/PP-HumanSeg/README.md)
10. [MODNet](https://github.com/ZHKKKe/MODNet)
11. [MODNet as ONNX](https://huggingface.co/Xenova/modnet/tree/main/onnx)
12. [Its input](https://huggingface.co/Xenova/modnet/raw/main/preprocessor_config.json)
13. [BiRefNet](https://github.com/ZhengPeng7/BiRefNet)
14. [BiRefNet lite as ONNX](https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/tree/main/onnx)
15. [Robust Video Matting](https://github.com/PeterL1n/RobustVideoMatting)
16. [RMBG-2.0](https://huggingface.co/briaai/RMBG-2.0)
17. [MediaPipe Selfie at Qualcomm](https://aihub.qualcomm.com/models/mediapipe_selfie)
18. [BEN2](https://huggingface.co/PramaLLC/BEN2)
19. [tract](https://github.com/sonos/tract)
20. [candle-onnx](https://github.com/huggingface/candle/tree/main/candle-onnx)
21. [ONNX in burn](https://burn.dev/books/burn/onnx-import.html)
22. [Features of ort](https://docs.rs/crate/ort/latest/features)
23. [tract-tflite](https://docs.rs/crate/tract-tflite/latest)
24. [candle](https://github.com/huggingface/candle)
25. [burn](https://github.com/tracel-ai/burn)
26. [ONNX Runtime](https://github.com/microsoft/onnxruntime)
27. [ort](https://github.com/pykeio/ort)
28. [DirectML in ONNX Runtime](https://onnxruntime.ai/docs/execution-providers/DirectML-ExecutionProvider.html)
