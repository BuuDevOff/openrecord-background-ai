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

@@SPEED@@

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
- A filter can fail or be late, and OpenRecord then shows the source as it is. Do
  not count on this one to hide something.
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
