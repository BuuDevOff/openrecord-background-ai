# OR Background AI

An [OpenRecord](https://openrecord.studio) plugin that removes, blurs or replaces
the background behind a person, without a green screen, on your computer only.

> **Not released, and not usable as it is.** The plugin needs a model that finds a
> person in a picture. None is part of this repository or of a package: one has to
> be approved first ([docs/MODELS.md](docs/MODELS.md)). Until then the plugin
> leaves the picture as it is and tells the user so. The rest is finished and
> tested.

![A drawn scene four times: as it is, blurred, replaced and removed](listing/banner.png)

The pictures here are **drawn**, and went through the plugin's own code. The mask
is the shape of the drawn person, given at 192 x 108 pixels as a model would
give it. It is not the answer of a model.

- Blurred room, a color, your own picture, or nothing at all.
- The edge of the mask is fitted to the picture, and steadied over time.
- Sensitivity, feather, and three modes: performance, balanced, quality.
- No picture leaves the computer. The plugin does not use the network.

Needs OpenRecord with host API 0.1.3 or later. It was not tried in the app yet.

User guide: [English](docs/guide.en.md), [français](docs/guide.fr.md).

## How it works

1. OpenRecord hands over a picture of the source, 1920 x 1080 at most.
2. It is made small and compared with the last one the model was given. When it
   hardly differs, the last mask is used again.
3. Otherwise one thread runs the model, always on the newest picture. Moving
   pictures do not wait for it. The more the model costs, the less often it is
   asked.
4. The mask is steadied: it follows at once where the picture moves, slowly where
   it does not. Then a guided filter fits it to the edges.
5. The full picture is drawn over the new background with it.

The model is loaded with the first source, and freed with the last.

| File | What it does |
|---|---|
| [`src/serve.rs`](src/serve.rs) | the conversation with OpenRecord, the notifications |
| [`src/filter.rs`](src/filter.rs) | when the model is asked, what is drawn meanwhile |
| [`src/worker.rs`](src/worker.rs) | the one thread of the model |
| [`src/model.rs`](src/model.rs) | the trait `Segmenter`, and tract, which runs ONNX files |
| [`src/steady.rs`](src/steady.rs), [`src/refine.rs`](src/refine.rs) | the mask over time, and at the edges |
| [`src/compose.rs`](src/compose.rs) | the backgrounds |
| [`src/settings.rs`](src/settings.rs) | `settings.json` |

## What it costs

**Without a model**: this is the plugin's own work. The time of a model comes on
top, on its own thread. Measured on 2026-12-31 on Windows 11, on a
Ryzen 7 7800X3D, with `tests/speed.rs`, a release build and 290 pictures of a drawn person who moves,
**while other builds kept the computer busy**: the 99th percentiles say more about
them than about the plugin. In milliseconds, median and 99th percentile.

What one picture takes on the thread that answers OpenRecord:

| Mode | Background | 1280 x 720 | 1920 x 1080 |
|---|---|---|---|
| performance | transparent | 2.2 / 8.0 | 3.2 / 7.5 |
| performance | color | 2.4 / 6.3 | 3.9 / 15.4 |
| performance | picture | 2.3 / 4.9 | 4.1 / 17.2 |
| performance | blur | 7.2 / 32.4 | 11.7 / 30.2 |
| balanced | transparent | 3.1 / 29.0 | 4.8 / 13.1 |
| balanced | color | 3.4 / 26.8 | 6.0 / 46.3 |
| balanced | picture | 3.2 / 10.5 | 4.9 / 9.8 |
| balanced | blur | 8.0 / 23.7 | 12.7 / 41.2 |
| quality | transparent | 5.2 / 61.7 | 6.4 / 14.7 |
| quality | color | 5.5 / 40.3 | 6.2 / 10.9 |
| quality | picture | 5.0 / 30.1 | 6.1 / 9.9 |
| quality | blur | 9.6 / 88.4 | 15.0 / 22.7 |

What the thread of the model does around the model, for each mask: 1.4 / 3.4 in
performance, 2.5 / 6.5 in balanced, 4.9 / 10.8 in quality.

Not counted: the way from OpenRecord to the plugin and back, and the memory used,
which was not measured. The program is a file of 28.6 MB, nearly all of it the
engine.

## Limits

- **No model.** So nothing is known of the quality of the masks on real people,
  nor of the speed of a real model in this engine, nor whether it reads the files
  of the models proposed.
- The engine runs on the processor only.
- OpenRecord has no settings for the filters of plugins yet: they are in a file,
  the same for every source.
- OpenRecord has no place where a filter can say how it does. A missing model is
  told by a notification, in English and French at once: a plugin is not told the
  language of the user.
- An image that does not move comes once. It waits up to 1.2 seconds for its
  mask. When the model takes longer than that to load, or when several such
  images come at the same time, one of them may stay all background until it is
  filtered again.
- The same way, when a video is paused its mask may be that of a picture a little
  before.
- The edge is fitted by brightness: it is less exact where the person and the
  background are as bright as each other.
- A gap narrower than a pixel of the model's mask stays: in the pictures above, a
  bit of the wall is left between the headphones and the face.
- A filter can fail or be late, and OpenRecord then shows the source as it is. Do
  not count on this one to hide something.
- `check.yml` cannot pass yet: the main branch of OpenRecord does not have the
  plugin kit, and `Cargo.lock` was made with a local copy of it. Run
  `cargo update -p openrecord-plugin-kit` once it is there.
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

The tests use a segmenter that finds what is orange
([`tests/common`](tests/common/mod.rs)), which is never part of the plugin, and a
tiny ONNX model that they write themselves, to run the real engine.

## License

The code is under the [MIT license](LICENSE). The pictures and the logo were drawn
for this plugin.
