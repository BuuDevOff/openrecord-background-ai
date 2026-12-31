# OR Background AI: user guide

[En français](guide.fr.md)

The plugin removes, blurs or replaces what is behind you, without a green
screen. Everything is worked out on your computer: no picture leaves it, and the
plugin never uses the network.

The model that finds you is Selfie Segmentation by Google. It is made for one
person in front of a wide camera, less than 4 metres away.

## Use it

1. Install the plugin in **Settings > Plugins** and turn it on.
2. In **Production**, pick your camera, and add **OR Background AI** to its
   filters.
3. Change the settings in the file below.

It works on sources whose picture arrives in memory: a camera, an image, a
video. A display or a window captured on the graphics card cannot be filtered,
and the inspector of OpenRecord says so.

## Settings

OpenRecord cannot show the settings of such a filter yet. They are in
`settings.json`, in the data folder of the plugin: **Settings > Plugins > Open
plugins folder**, then `data/studio.openrecord.background-ai`. The file is
written when the plugin first starts. Save it: the plugin follows within about
2 seconds. The settings are the same for every source.

| Setting | Values | What it does |
|---|---|---|
| `background` | `"blur"`, `"transparent"`, `"color"`, `"picture"` | what is behind you. Transparent shows the scene below |
| `blur` | 0 to 100 | how much the room is blurred |
| `color` | `"#rrggbb"` | the color behind you |
| `picture` | a file name | your picture: put it in the same folder, or write its whole path with `/`. PNG, JPEG or WebP. It fills the picture and is cut to its shape |
| `sensitivity` | 0 to 100 | higher keeps more of what is in doubt. Raise it when a part of you goes, lower it when a part of the room stays |
| `feather` | 0 to 100 | how soft the edge is |
| `smoothing` | 0 to 100 | how much a trembling edge is calmed. What moves is still followed at once |
| `edges` | `true`, `false` | fit the mask to the edges of the picture |
| `mode` | `"performance"`, `"balanced"`, `"quality"` | see below |
| `inference-size` | 0, or 64 to 1024 | the long side, in pixels, of the picture the model is given. 0 leaves it to the mode. It changes nothing with the plugin's own model, which always sees 256 x 144 |

| Mode | Masks a second, at most | The model rests | The mask is fitted at |
|---|---|---|---|
| `performance` | 10: every third picture of a camera at 30 pictures a second | 3 times as long as it worked | 256 pixels |
| `balanced` | 15: every other picture | as long as it worked | 384 pixels |
| `quality` | 30: each picture | never | 512 pixels |

Between two masks the last one is fitted to the new picture. When the picture
hardly changes, the last mask is used again and the model does nothing.

## Good to know

- Until the first mask is there, everything is background: your room is not
  shown while the model loads. OpenRecord itself may show the source without the
  filter for a moment when it starts, when the plugin is slow, or when it stops.
  **Do not count on this plugin to hide something that must not be seen.**
- A person who has the same brightness as the wall behind them has a less exact
  edge.
- After a change of settings, an image that does not move keeps its look until
  it is filtered again: take the filter off and put it back.

## Another model

Put `model.onnx` in the data folder, and beside it `model.json`, which says how to
talk to it ([the fields](MODELS.md#modeljson)). The plugin uses it within about 2
seconds if its own had failed, else the next time it starts to filter. Use one
whose license allows it.

## Notifications

| Text | What to do |
|---|---|
| The data folder holds a model without one of its files | you put another model there: add the file named, or take both away to have the plugin's own back |
| The model cannot be used | the text in brackets says why. Replace the files: the plugin tries again by itself |
| No background picture is set, or it cannot be read | check `picture`. The color is shown meanwhile |
| `settings.json`: value not taken | the settings named keep their first value |
| `settings.json` cannot be read | a comma or a quote is missing. Delete the file and restart the plugin to have a new one |
