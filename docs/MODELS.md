# Which model

The plugin needs a model that finds the person in a picture. **None is part of
this repository or of a package.** The owner of the project approves one first.
This page is what was found on public pages on 2026-12-31. No model was
downloaded, so nothing here was tried: neither the picture quality nor the speed
in this plugin, nor whether the engine runs the file.

"Not found" means that the pages read do not say it.

## Models that may be redistributed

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

## Not to be used, or not clear enough

| Model | Why |
|---|---|
| Robust Video Matting | GPL-3.0 [15] |
| RMBG-2.0 (BRIA) | CC BY-NC 4.0: not for commercial use without a contract [16] |
| The files Qualcomm made from Selfie Segmentation | the original is Apache-2.0, their files have a license of Qualcomm's own [17] |
| PP-HumanSegV2-Lite, portrait (Baidu) | its page gives no license for the weights [9]. To be looked at again if one is found: 5.4 MB, 256 x 144, 15.86 ms on one thread of a Snapdragon 855 |
| BEN2 | tagged MIT, but its page sends commercial users to the sales department [18]: not clear enough |

## Recommendation

1. **Selfie Segmentation, landscape (Google).** The license of the weights is
   written by their author, the file is the smallest by far, and it was made for
   one person in front of a camera. Its shape is that of a webcam. The plugin
   fits the mask to the edges of the full picture afterwards, which suits a small
   mask.
2. **PP-HumanSeg of OpenCV Zoo** as the second choice, if the first misses too
   much. It is already an ONNX file, from a known project.
3. **MODNet** for a later "best" choice. Its input holds about 13 times the
   pixels of the first: expect it to be much slower. No figure was found.

For the first one, the ONNX files [3][5] were converted by the ONNX Community,
whose pages do not say from which file or how. Better: take the TFLite file from
Google and convert it here with a script that is kept, then compare both answers
on a few pictures. There is also a crate `tract-tflite` [23], of the same authors
as the engine: it may read Google's file as it is. It was not tried.

### What approving means

Say yes to: the model, the address of the file, its size, its SHA-256. Then:

1. Put `model.onnx` and `model.json` in the data folder of the plugin and see
   that it runs. Compare the speed with the time a picture lasts.
2. Look at real people: hair, hands, headphones, glasses, a chair, bad light,
   different skins.
3. Build the model into the program (`include_bytes!`): OpenRecord packs one
   program for each system, and no other file for a compiled plugin.
4. Add the license and the name of the author of the model to the package and to
   the README.
5. Take the condition out of `.github/workflows/release.yml`.

## The engine

| Engine | License | Runs | Why, or why not |
|---|---|---|---|
| **tract** 0.23 [19] | MIT or Apache-2.0 | on the processor | **Chosen.** Reads ONNX while the plugin runs, builds from crates.io, downloads nothing. |
| candle | MIT or Apache-2.0 [24] | processor, NVIDIA cards [24] | Its ONNX part needs `protoc` installed on the computer that builds [20]. |
| burn | MIT or Apache-2.0 [25] | processor, and the cards of NVIDIA, AMD, Intel and Apple [25] | Turns an ONNX file into Rust code when the program is built [21]. Good once a model is chosen, but it cannot read a file the user puts there. |
| ONNX Runtime, by `ort` | MIT [26]; `ort` is MIT or Apache-2.0 [27] | processor, and on Windows any card with DirectX 12 through DirectML, which gets no new features any more [28] | By default it **downloads a built library** (`download-binaries` [22]), which is not allowed here yet. `load-dynamic` takes a library put beside the program instead, which would have to be downloaded and packed all the same. |

The license of every crate the plugin is built from was read with `cargo tree`,
tract's and the others': MIT, Apache-2.0, Zlib and Unicode, or a choice that holds
one of them.

The engine stands behind the trait `Segmenter` in `src/model.rs`: another one is
one more `impl`.

If the first model turns out too slow on the processor, the next step is burn on
the graphics card, or ONNX Runtime with DirectML if its download is approved.

## `model.json`

It says how to talk to a model. This one is written from the pages above for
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
