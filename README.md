# OR Background AI

An [OpenRecord](https://openrecord.studio) plugin that removes, blurs or replaces
the background behind a person, without a green screen, on your computer only.

![A drawn scene four times: as it is, blurred, replaced and removed](listing/banner.png)

The scene is **drawn**. It went through the plugin with its own model, and nothing
was retouched. How it does with real people is for you to judge with your camera.

- Blurred room, a color, your own picture, or nothing at all.
- The edge of the mask is fitted to the picture, and steadied over time.
- Sensitivity, feather, and three modes: performance, balanced, quality.
- No picture leaves the computer. The plugin does not use the network.

Needs an OpenRecord version after 1.0.0-beta.1 (host API 0.1.4). It was not tried
in the app yet.

User guide: [English](docs/guide.en.md), [français](docs/guide.fr.md).

## How it works

1. OpenRecord hands over a picture of the source, 1920 x 1080 at most.
2. It is made small and compared with the last one the model was given. When it
   hardly differs, the last mask is used again.
3. Otherwise one thread runs the model, always on the newest picture, and at
   most on every other picture of a camera at 30 pictures a second (balanced, the
   first setting). Moving pictures do not wait for it: the last mask is drawn
   again. The more the model costs, the less often it is asked.
4. The mask is steadied: it follows at once where the picture moves, slowly where
   it does not. Then a guided filter fits it to the edges.
5. The full picture is drawn over the new background with it. The room out of
   focus is worked out again with each mask, not with each picture.

Once it runs, the thread that draws asks the system for no memory when a picture
comes: what it needs is kept from one picture to the next. The engine does ask
for some at each run of the model.

The model is loaded with the first source, and freed with the last.

| File | What it does |
|---|---|
| [`src/serve.rs`](src/serve.rs) | the conversation with OpenRecord, the notifications |
| [`src/filter.rs`](src/filter.rs) | when the model is asked, what is drawn meanwhile |
| [`src/worker.rs`](src/worker.rs) | the one thread of the model |
| [`src/model.rs`](src/model.rs) | the trait `Segmenter`, the plugin's own model, and tract, which runs it |
| [`model/`](model) | the model, its license, and the scripts that made and checked it |
| [`src/steady.rs`](src/steady.rs), [`src/refine.rs`](src/refine.rs) | the mask over time, and at the edges |
| [`src/compose.rs`](src/compose.rs) | the backgrounds |
| [`src/spare.rs`](src/spare.rs) | the memory kept from one picture to the next |
| [`src/settings.rs`](src/settings.rs) | `settings.json` |

## What it costs

Measured on 2026-12-31 on Windows 11, on a Ryzen 7 7800X3D, with `tests/speed.rs`,
a release build, the plugin's own model, and a drawn person who moves with the
noise of a camera. Other programs kept the computer busy. In milliseconds, median
and 99th percentile.

What one picture takes on the thread that answers OpenRecord, 180 pictures that
come 60 a second, which asks more of the model than a camera at 30:

| Mode | Background | 1280 x 720 | 1920 x 1080 |
|---|---|---|---|
| performance | transparent | 1.5 / 2.4 | 2.0 / 3.3 |
| performance | color | 1.8 / 2.6 | 3.3 / 4.3 |
| performance | picture | 1.9 / 2.7 | 3.3 / 4.4 |
| performance | blur | 3.1 / 4.5 | 6.4 / 8.0 |
| balanced | transparent | 2.4 / 3.3 | 4.3 / 17.7 |
| balanced | color | 2.7 / 3.7 | 4.8 / 8.3 |
| balanced | picture | 2.6 / 3.8 | 4.6 / 5.7 |
| balanced | blur | 3.9 / 6.2 | 7.4 / 10.9 |
| quality | transparent | 3.9 / 4.6 | 5.0 / 6.6 |
| quality | color | 4.5 / 5.1 | 5.5 / 6.7 |
| quality | picture | 4.5 / 5.1 | 6.3 / 7.3 |
| quality | blur | 8.0 / 8.6 | 9.5 / 12.3 |

The model, on its own thread: 6.4 / 7.7 for one mask, 78.8 / 88.2 to load it, 0.4 /
0.7 to free it. It is asked at most every third picture of a camera at 30 pictures
a second in performance, every other one in balanced, each one in quality.

The program itself, in the hands of a host that sends 1920 x 1080 at 30 pictures
a second for 10 seconds, with the blurred background:

| Mode | A picture there and back | Processor time in 10 s | Memory of its own | Once the source is gone |
|---|---|---|---|---|
| performance | 8.8 / 11.5 | 3.6 s | 8.4 MB | 2.4 MB |
| balanced | 11.8 / 12.8 | 4.9 s | 13.2 MB | 2.3 MB |
| quality | 14.2 / 15.1 | 7.6 s | 19.9 MB | 3.2 MB |

The way there and back counts 8 MB of picture through a pipe each way. The memory
and the processor time were not measured at 1280 x 720. Before its
first source the program holds 0.7 MB. Balanced is the first setting; performance
costs about a quarter less processor. The program is a file of 28.8 MB, most of
it the engine.

## Limits

- The quality of the masks on real people was not judged. The makers of the model
  say that it may miss thin parts such as fingers, that bad light and fast moves
  make it worse, and that it is made for one person less than 4 metres away.
  Headphones and what you hold may count as background.
- The model sees 256 x 144 pixels of a wide picture. An upright picture is squeezed
  into that shape: expect less.
- The engine runs on the processor only.
- OpenRecord has no settings for the filters of plugins yet: they are in a file,
  the same for every source.
- OpenRecord has no place where a filter can say how it does. A model that
  cannot be used is told by a notification, in English and French at once: a plugin is not told the
  language of the user.
- An image that does not move comes once. It waits up to 1.2 seconds for its
  mask. When the model takes longer than that to load, or when several such
  images come at the same time, one of them may stay all background until it is
  filtered again.
- The same way, when a video is paused its mask may be that of a picture a little
  before.
- The edge is fitted by brightness: it is less exact where the person and the
  background are as bright as each other.
- A filter can fail or be late, and OpenRecord then shows the source as it is. Do
  not count on this one to hide something.
- `check.yml` and `release.yml` cannot pass yet: the main branch of OpenRecord
  does not have the plugin kit, and `Cargo.lock` was made with a local copy of
  it. Run `cargo update -p openrecord-plugin-kit` once it is there.
- Not tried: in the OpenRecord app, with a real camera, on Linux and on macOS.

## Build and test

Rust 1.100, and a C compiler for the fast parts of tract.

```sh
cargo test
cargo test --release --test speed -- --ignored --nocapture
cargo run --release --example pictures   # draws the pictures of the listing
```

The plugin kit is the crate `openrecord-plugin-kit` of OpenRecord. Until the main
branch of OpenRecord has it, build with a local copy:

```sh
cargo --config 'patch."https://github.com/BuuDevOff/OpenRecord".openrecord-plugin-kit.path="<OpenRecord>/crates/plugin-kit"' test
```

Most tests use a segmenter that finds what is orange
([`tests/common`](tests/common/mod.rs)), which is never part of the plugin. The
plugin's own model is held against the answers of Google's runtime for the same
pictures ([`tests/reference`](tests/reference), [docs/MODELS.md](docs/MODELS.md)).
The pictures of the tests are drawings and plain shapes: none shows a real person.
[`tests/memory.rs`](tests/memory.rs) counts the times the thread that draws asks
for memory.

## License

The code is under the [MIT license](LICENSE). The pictures and the logo were drawn
for this plugin.

The model, [`model/selfie_segmenter_landscape.onnx`](model), is **MediaPipe Selfie
Segmentation by Google**, under the [Apache License 2.0](model/LICENSE.txt). It was
converted from TensorFlow Lite by [`model/convert.py`](model/convert.py), the
weights being the same numbers. The program holds the model and its license, and
writes the license in its data folder. The plugin is not affiliated with Google.
