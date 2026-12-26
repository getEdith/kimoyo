# Image edit plans

`image-edit` takes one picture and one JSON edit plan and renders the edited
picture: rotation, flips, straightening and cropping, light and color
adjustments, a film look, redactions, text, shapes, freehand drawings,
stickers, pictures on top and a frame. Every operation is described by the
plan, so the same plan on the same picture always renders the same result.
Pass the plan inline as a JSON string in `plan`, or as the path of a JSON file
in `plan_file`.

```sh
kimoyo image-edit photo.jpg --plan-file edit.json --output edited.jpg
kimoyo image-edit photo.jpg --plan '{"version":1,"turns":1,"preset":"chrome"}'
kimoyo image-edit photo.jpg --plan-file edit.json --max-size 900 --output preview.png
```

## Arguments

| Argument | Meaning |
| --- | --- |
| `input` | The source picture. Its EXIF orientation is applied first. An animated GIF, PNG or WebP renders the plan on every frame when the output is GIF or PNG, with the same frame count, delays and loop count; other outputs use the first frame and say so in `warnings`. |
| `plan` or `plan_file` | The edit plan, described below. |
| `max_size` | Optional, 16 to 20000. Fits the result within this many pixels on its longest side. The source is scaled down first, so a 900 pixel preview of a large photo renders in milliseconds. |
| `format` | Optional: jpeg, png, webp, heic, avif, tiff, bmp, gif, qoi, pnm or farbfeld. The default comes from the output extension, else the source format when Kimoyo writes it, else PNG. A frame that leaves transparent corners (rounded, shadow) switches a format without transparency to PNG. |
| `quality` | 1 to 100, default 92, for JPEG, WebP, HEIC and AVIF. |
| `keep_metadata` | Copy EXIF and XMP from the source into the result, with the orientation reset. Off by default. |
| `output`, `overwrite` | Where to write; an existing file is replaced only with `overwrite`. |

The result reports `width`, `height` and `format` (and `frames` for an
animation).

## Units

- Positions and sizes are fractions from 0 to 1 with the origin at the top-left
  corner. The crop is measured on the picture after turns, flips and
  straightening. Layer frames are measured on the cropped canvas, before the
  frame is added.
- Angles are degrees, clockwise.
- Text size is a fraction of the canvas height; stroke and line widths are
  fractions of the canvas's shorter side.
- Colors are `#rrggbb` or `#rrggbbaa`.

## Plan

```json
{
  "version": 1,
  "turns": 1,
  "flip_horizontal": false,
  "flip_vertical": false,
  "straighten": 2.5,
  "crop": { "x": 0.05, "y": 0.1, "width": 0.9, "height": 0.8 },
  "adjust": { "exposure": 0.2, "contrast": 0.15, "warmth": 0.3, "vignette": 0.4 },
  "preset": "chrome",
  "preset_strength": 0.8,
  "layers": [
    { "kind": "redact", "style": "pixelate", "strength": 0.6, "frame": { "x": 0.6, "y": 0.1, "width": 0.2, "height": 0.1 } },
    { "kind": "text", "text": "Summer 2026", "font": "Helvetica Neue", "size": 0.08, "color": "#FFFFFF", "align": "center", "bold": true, "shadow": true, "frame": { "x": 0.1, "y": 0.75, "width": 0.8, "height": 0.15 } },
    { "kind": "shape", "shape": "arrow", "stroke_color": "#FF3B30", "stroke_width": 0.01, "start": { "x": 0, "y": 1 }, "end": { "x": 1, "y": 0 }, "frame": { "x": 0.2, "y": 0.3, "width": 0.2, "height": 0.2 } },
    { "kind": "sticker", "text": "🎉", "frame": { "x": 0.8, "y": 0.8, "width": 0.15, "height": 0.15 }, "rotation": -12 }
  ],
  "frame": { "style": "polaroid", "width": 0.04, "color": "#FFFFFF" }
}
```

Every field except `version` is optional. Unknown fields, out of range values
and fields that do not belong to a layer's kind are refused with an error that
names them.

| Field | Default | Meaning |
| --- | --- | --- |
| `version` | | Always 1. |
| `turns` | 0 | Quarter turns clockwise, 0 to 3. |
| `flip_horizontal`, `flip_vertical` | false | Mirror the picture after the turns. |
| `straighten` | 0 | -45 to 45 degrees clockwise. The picture is rotated about its center and enlarged just enough that no blank corners show; the canvas becomes `round(size × scale)` with `scale = min(w / (w cos a + h sin a), h / (w sin a + h cos a))`. |
| `crop` | whole picture | `{x, y, width, height}`. A crop that leaves no pixels is an error. |
| `adjust` | all 0 | See below. |
| `preset` | none | none, mono, noir, chrome, fade, instant, process, tonal, transfer, sepia, vivid, warm, cool or vintage. |
| `preset_strength` | 1 | 0 to 1, a linear mix from the adjusted picture to the preset. |
| `layers` | [] | Drawn in order, see below. |
| `frame` | none | See below. |

The plan renders in this order: the source (upright), turns, flips,
straightening, crop, adjustments and the preset, every redaction, the other
layers, the frame, then `max_size`.

### Adjustments

`exposure`, `brightness`, `contrast`, `saturation`, `vibrance`, `warmth`,
`tint`, `highlights` and `shadows` go from -1 to 1; `sharpness`, `vignette` and
`grain` from 0 to 1. They apply in this order, as Edith Studio's photo editor
applies them with Core Image:

| Step | Effect |
| --- | --- |
| exposure | Multiplies by 2^(2 × exposure). |
| brightness, contrast, saturation | Saturation scales the distance from the luma (Rec. 709 weights) by `1 + saturation`, brightness adds `0.25 × brightness`, contrast scales the distance from 0.5 by `1 + 0.5 × contrast`. |
| vibrance | Raises the saturation of muted colors more than of saturated ones. |
| warmth, tint | White balance from a neutral of 6500 K to `6500 - 2600 × warmth` K and a tint of `60 × tint`. |
| highlights below 0, shadows | Darkens highlights by `0.8 × highlights` and lifts or deepens shadows. |
| highlights above 0 | A tone curve that lifts the upper mid-tones by up to 0.12. |
| sharpness | Sharpens luminance by `1.2 × sharpness` with a 1.6 pixel radius. |
| preset | The film look, mixed by `preset_strength`. |
| vignette | Darkens the corners with intensity `1.6 × vignette`. |
| grain | Adds monochrome film grain of strength `0.25 × grain`, keeping transparency. |

The eight looks mono, noir, chrome, fade, instant, process, tonal and transfer
are color lookup tables measured from Apple's Core Image photo effects by
`scripts/photo-effect-luts.swift`, so they look the same on every platform.
Sepia is a sepia tone at 0.9; vivid is saturation 1.35 and contrast 1.08 then
vibrance 0.4; warm is warmth 0.6 and tint 0.1; cool is warmth -0.6 and tint
-0.05; vintage is sepia at 0.35, the fade look and a vignette of 0.8.

### Layers

Every layer has `kind`, `frame` (`{x, y, width, height}` on the cropped
canvas; default the whole canvas), `rotation` (degrees clockwise about the
frame's center, default 0) and `opacity` (0 to 1, default 1). A translucent
layer is drawn as a group, so its overlapping parts do not add up.

| Kind | Fields |
| --- | --- |
| `redact` | `style`: blur, pixelate (default) or solid; `strength` 0 to 1 (default 0.6) sets the blur radius (`max(4, shorter side of the area × (0.08 + 0.25 × strength))`) or the cell size (`max(4, shorter side × (0.06 + 0.2 × strength))`); `color` for solid (default black). Every redaction applies to the adjusted picture before any other layer, so text and drawings stay sharp on top. Rotation and opacity do not apply. |
| `text` | `text` (required; new lines start new paragraphs), `font` (see Fonts, default sans), `size` (fraction of the canvas height, default 0.07), `color` (default white), `align` left, center (default) or right, `bold` (default true), `italic`, `stroke_color` and `stroke_width` (an outline drawn over the fill, `stroke_width × font size` wide), `shadow` (default true: black at 55%, `0.04 × size` down, blurred by `0.14 × size`), `background` (a rounded rectangle over the frame with radius `min(frame height / 2, 0.3 × size)`). Text wraps between words inside the frame width, breaks a word that is wider than the frame, and is centered vertically in the frame. |
| `shape` | `shape` (required): rectangle, ellipse, line or arrow; `stroke_color` (default #FF3B30), `stroke_width` (fraction of the shorter side, at least 1 pixel, default 0.008), `fill` (rectangle and ellipse), `corner_radius` (fraction of the rectangle's shorter side), `start` and `end` (`{x, y}` inside the frame, defaults bottom-left and top-right) for lines and arrows. Ends and corners are round; an arrow head is `max(4 × line width, 10)` pixels long. |
| `drawing` | `strokes` (required): an array of strokes, each an array of `{x, y}` points inside the frame; `color` (default #FF3B30), `width` (fraction of the shorter side, default 0.01), `highlighter` (2.5 times wider, square ends, 40% opacity). A stroke of one point is a dot. |
| `sticker` | `text` (required): emoji, drawn with the system's color emoji font at 82% of the frame height, scaled down to fit the frame width and centered. |
| `image` | `path` (required): a picture drawn as large as fits inside the frame, keeping its proportions. A missing file is an error. |

### Frame

`{style, width, color, radius}`: `style` is solid (default), rounded, polaroid
or shadow; `width` is a fraction of the shorter side (default 0.04); `color`
defaults to white; `radius` (rounded) is a fraction of the framed picture's
shorter side (default 0.06).

| Style | Result |
| --- | --- |
| solid | A border of `width` on every side. |
| polaroid | Sides of `max(width, 0.035)`, a bottom of `max(3.5 × width, 0.12)` of the shorter side. |
| rounded | A border with rounded outer corners; the corners are transparent. |
| shadow | Transparent padding of `max(width, 0.05)` with a soft drop shadow under the picture. |

## Fonts

`font` takes `sans`, `bold` or `mono` for the Geist faces built into Kimoyo, an
installed font family (`Helvetica Neue`), full name (`Avenir Next Demi Bold`)
or PostScript name (`AvenirNext-DemiBold`), or the path of a .ttf, .otf or .ttc
file. Installed fonts are read from the system font folders only when a name
that is not built in is asked for. `bold` and `italic` pick the matching face
of the family; when the family has none, the outlines are emboldened or slanted.
A name that matches no font is an error that names it. Emoji that the font
lacks are drawn from the system's color emoji font (Apple Color Emoji on macOS,
Noto Color Emoji on Linux). The same names work for `font` in `add-text`,
`image-watermark` and `meme-generator`.

## Matching Edith Studio

The renderer follows Edith Studio's Core Image photo editor step by step.
These are the differences measured on a 600 by 400 synthetic picture against a
Core Image and Core Graphics reference on macOS, in 8-bit levels per channel:
the mean over every pixel and the largest anywhere. Geometry, crops, frames,
shapes, drawings and redactions match to within one level away from shape
edges, where antialiasing differs.

| Edit | Mean | Max |
| --- | --- | --- |
| turns, flips, crop, solid and polaroid frames, solid redaction | 0 | 0 |
| straighten 7.5 and -12 | 0.02 | 1 |
| exposure, brightness, contrast, saturation, warmth, tint (each ±0.5 to ±1) | 0.00 | 1 |
| vibrance 0.3, 0.6, -0.6 | 0.15 to 0.32 | 6 |
| highlights 0.35, 0.6, -0.3, -0.6 | 0 to 0.88 | 8 |
| shadows 0.3, 0.6, -0.6 | 0.15 to 0.55 | 4 |
| sharpness 0.7 | 0.81 | 72 at the picture's border |
| vignette 0.6 | 0.19 | 1 |
| every adjustment at once | 1.48 | 38 |
| exposure 0.5 then highlights -0.6 | 2.74 | 34 |
| mono, noir, chrome, fade, instant, process, tonal, transfer | 0.14 to 0.44 | 11 |
| sepia, vivid, warm, cool, vintage | 0 to 0.16 | 4 |
| chrome at strength 0.5 | 0.11 | 3 |
| pixelate and blur redaction | 0.03 | 1 |
| rounded and shadow frames | 0.04 | 29 at the rounded corner edge |
| text with shadow, wrapping, stroke and background | 0.23 to 0.59 | glyph edges |
| sticker | 0.10 | emoji edges |

Grain is random, so it matches Core Image's strength and spread rather than its
pixels.
