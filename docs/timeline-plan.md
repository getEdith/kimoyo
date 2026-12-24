# Timeline plans

`timeline-render` takes one JSON edit plan and renders it to an H.264 MP4, PNG
stills of chosen frames, or the mixed sound alone. A plan describes a canvas,
the files it draws from, picture clips laid out in output frames and sound
clips laid out under them. Nothing in a plan is relative to the current
playhead, so the same plan always renders the same frames. Pass the plan inline
as a JSON string in `plan`, or as the path of a JSON file in `plan_file`.

```sh
kimoyo run timeline-render --args '{"plan_file": "edit.json", "output": "edit.mp4"}'
kimoyo run timeline-render --args '{"plan_file": "edit.json", "mode": "frames", "frames": ["0", "90"], "output": "stills/"}'
kimoyo run timeline-render --args '{"plan_file": "edit.json", "mode": "audio", "output": "mix.wav"}'
```

## Units

- Output positions (`start`, `end`, clip `fade_in` and `fade_out`,
  `canvas.frames`, `start_frame`, `end_frame`, `frames`) are whole output frames
  at `canvas.fps`. Frame `n` starts at `n * den / num` seconds.
- Source positions (`in`, `duration`) and sound fades are seconds into the
  source file.
- Pixels are canvas pixels from the top-left corner. Positions and sizes are
  rounded to even numbers so 4:2:0 chroma stays aligned.

## Plan

```json
{
  "version": 1,
  "canvas": {
    "width": 1920,
    "height": 1080,
    "fps": { "num": 30000, "den": 1001 },
    "frames": 900,
    "background": "#101014"
  },
  "sources": [
    { "id": "screen", "path": "recording.mov", "kind": "video" },
    { "id": "logo", "path": "logo.png", "kind": "image" },
    { "id": "music", "path": "music.m4a", "kind": "audio" }
  ],
  "clips": [
    { "source": "screen", "start": 0, "end": 900, "in": 12.5, "fit": "fit" },
    {
      "source": "logo",
      "start": 30,
      "end": 120,
      "rect": { "x": 1600, "y": 40, "width": 280, "height": 120 },
      "opacity": 0.9,
      "fade_in": 15,
      "fade_out": 15,
      "mute": true
    }
  ],
  "audio": [
    { "source": "music", "start": 0, "in": 4, "duration": 30, "gain_db": -12, "fade_in": 1, "fade_out": 2 }
  ]
}
```

### canvas

| field | type | meaning |
|---|---|---|
| `width`, `height` | even integer, 16 to 8192 | output size in pixels |
| `fps` | `{num, den}` | exact output frame rate, 1 to 240 frames per second |
| `frames` | integer, optional | timeline length; defaults to the latest clip `end` |
| `background` | sRGB color, default `#000000` | fill behind and between clips |
| `color` | `rec709` or `display-p3`, default `rec709` | output colour space; `display-p3` needs plan version 2 |

### sources

Every clip names a source by `id`. `kind` is `video`, `image` or `audio`.
Video sources use their first video track, display-oriented, and their first
sound track when a clip plays their sound. Any file `video-inspector` or
`audio-inspector` reads can be a source.

### clips

Clips are drawn in plan order, so a later clip covers an earlier one where they
overlap. A clip is shown on frames `start` up to, not including, `end`. In a
version 2 plan both may lie between two frames, such as 30.369: the picture then
changes on the first frame at or after that moment, and the clip's own sound
changes at the moment itself, on the nearest sample.

| field | default | meaning |
|---|---|---|
| `source` | | a video or image source id |
| `start`, `end` | | output frames |
| `in` | 0 | source second the clip starts from, at `start` |
| `speed` | 1 | source seconds per output second, 0.0625 to 16 |
| `fit` | `fit` | `fit` shows the whole picture inside `rect`, `fill` covers `rect` and crops the middle, `stretch` scales to `rect` |
| `rect` | whole canvas | `{x, y, width, height}`; may reach past the canvas edges, up to 32768 pixels away |
| `opacity` | 1 | 0 to 1 |
| `fade_in`, `fade_out` | 0 | frames over which opacity ramps from and to zero; the clip's sound fades with it |
| `gain_db` | 0 | gain for the clip's own sound, -60 to 30 dB |
| `mute` | false | leave the clip's own sound out; a version 1 plan must set it on a clip whose `speed` is not 1 |

The source frame for output frame `n` is the last source frame whose
presentation time is at or before `in + (n - start) * den / num * speed`, so a
slow or held clip repeats frames rather than blending them.

### audio

Sound clips play on top of the clips' own sound and are mixed to 48 kHz stereo,
or to the `sample_rate` (44100, 48000 or 96000) and `channels` (`mono` or
`stereo`) the render asks for. Every source is brought to the output's channels
on its own, at full level: a mono source keeps its level in both, a stereo
source in a mono mix adds both channels at -3 dB each, and in a 5.1 source the
fronts stay at full level, the centre and surrounds are added at -3 dB (in
mono the centre stays at full level, the fronts are added at -3 dB and the
surrounds at -6 dB, or -3 dB when the file's layout names them back
surrounds) and the low-frequency channel is left out. A file with six channels
and no layout, or a wrong one, is read as 5.1, so its voice channel is kept. PCM
sound clips at full level; AAC keeps what is above it. Sound that ends early is
followed by silence.

| field | default | meaning |
|---|---|---|
| `source` | | an audio or video source id |
| `start` | | output frame the sound starts on, before the timeline's end; may lie between two frames in plan version 2 |
| `in` | 0 | source second to start from |
| `duration` | rest of the source | seconds to play, at most 172800 |
| `gain_db` | 0 | -60 to 30 dB |
| `fade_in`, `fade_out` | 0 | seconds; `fade_out` needs `duration` |
| `speed` | 1 | source seconds per output second, 0.0625 to 16, pitch kept; needs plan version 2 |
| `volume` | none | `[{time, level}]`: a volume curve, see below; needs plan version 2 |
| `loop` | false | start again from the source's beginning each time it ends, until `duration` or the timeline's end; needs plan version 2 |

`duration` and the fades count output seconds, so a sound at `speed` 2 plays
`2 * duration` seconds of its source.

`volume` is a curve of points in time order: `time` counts seconds from the
sound's start and `level` runs from 0 to 1. The level moves in a straight line
from one point to the next, and holds the first level before the first point and
the last level after the last one. Where points share a time the level jumps: the
later point in the list wins from that sample on. The curve multiplies `gain_db`
and the fades.

A looped sound starts at `in` and every later pass starts at the source's
beginning, with no gap. An `in` past the source's end wraps around.

## Outputs

| `mode` | writes | notes |
|---|---|---|
| `video` | `.mp4` or `.mov` with AAC sound, or 24-bit PCM in `.mov` with `audio_codec` pcm | `codec` is h264, hevc or prores (hevc and prores through VideoToolbox on macOS), `bit_depth` sets the sample depth (see [Bit depth](#bit-depth)), `output_width` and `output_height` a smaller picture (see [Output size](#output-size)), `speed` picks the encoder effort or `hardware`, `quality` the picture quality or `video_bitrate` an average video bitrate instead, `keyframe_interval` the most frames between keyframes, `require_hardware` insists on a hardware encoder, `bitrate` the AAC bitrate, `start_frame`/`end_frame` a range |
| `frames` | `frame-NNNNNN.png` in the `output` folder | `frames` lists the frame numbers |
| `audio` | `.wav` or `.aiff` (24-bit) or `.m4a` (AAC) | `start_frame`/`end_frame` a range |
| `gif` | `.gif` | `gif_fps` pictures per second (default 15), `max_width` shrinks a wider canvas to that width (0 keeps it), `play_once` stops after one pass instead of looping |

`video_bitrate` is an average in kbps for h264 and hevc, on hardware and
software encoders, with frame reordering allowed and no peak limit. Simple
pictures use less. It cannot be combined with `quality`. `keyframe_interval` is
a limit: a scene cut can start a keyframe earlier. `require_hardware` encodes on
a hardware encoder whatever the `speed`, and stops with an error when the
computer has none for the codec and size. ProRes and the other modes refuse all
three options.

### Output size

`output_width` and `output_height` render `video` mode smaller than the canvas.
The whole frame is composed at that size, not rendered at the canvas size and
scaled down: pictures, text, cursor, camera and effects are drawn on the
smaller frame, as in Studio's export. The plan keeps its canvas pixels, and
clip and camera rectangles and the blur of a clip's `background` shrink with
the frame. An annotation's `blur.amount` counts output pixels and stays as
written, so the render is the same as that of a plan whose canvas has the
output size.

Both sides are even numbers from 16 up to the canvas side. With only one of
them set, the other follows the canvas shape, rounded to an even number. With
both set they must keep the canvas shape to within 2 pixels, so 1920x1080 can
become 854x480 or 852x480 but not 640x480.

### Bit depth

| `bit_depth` | h264 | hevc | prores 422 profiles | prores 4444 |
|---|---|---|---|---|
| `auto` (default) | 8 | 8 | 10 | 12 |
| `8` | 8 | 8 | 8 | 8 |
| `10` | refused | 10 (Main 10) | 10 | 10 |
| `12` | refused | refused | refused | 12 |

A 10-bit or 12-bit ProRes render keeps more than 8 bits all the way: videos
with more than 8 bits and pictures with 16 are read at full depth, scaled at
that depth or at 12 bits, and every frame is composed in linear light and
handed to the encoder as 10-bit 4:2:2, or 4:4:4 for ProRes 4444. Sources with
4:2:2 or 4:4:4 chroma keep it. BT.601 videos are converted to BT.709 at 12
bits. The cursor, camera and text are 8-bit pictures drawn into that composite.

### Output colour

`output_color` sets the colour space of the output whatever `canvas.color`
says: `rec709` or `display-p3` converts the picture and writes the matching
tags, in every mode but `audio` and for plans of either version. The render is
the same as that of a plan with that `canvas.color`. `canvas`, the default,
keeps the plan's own.

### Colour

Colour follows Apple's ITU-R 709 convention on every platform, so a plan
renders the same pixels as a Core Image export of the same edit: video is read
as BT.709 limited-range Y'CbCr with chroma interpolated from the centre of each
2x2 block, and the 709 transfer is a 1.9609375 gamma (1.961 as Core Image's
half-precision value), not the broadcast BT.709
curve, that turns into a straight line of slope 1/16 below code value 14, the
way Apple's colour management limits the curve's slope near black. Values that
Y'CbCr puts below zero stay negative through blends instead of clipping to
black. A video or picture clip drawn at about 0.435 of its size or less, such
as a 5120x2880 screen on a 1920x1080 canvas, is sampled in linear light from a
half-size copy, as Core Image does, and halved again for each further halving
of that scale. Frames where every picture is opaque and none is shrunk that far
are copied as Y'CbCr, except in 10-bit and 12-bit ProRes renders. Frames with
any fade or partial opacity are blended in linear light, the way Core Image
blends, then encoded back with the same gamma. Colours in a plan, such as
`background`, are sRGB and are converted to that gamma, so `#101014` comes out
as 17, 17, 20. Frames mode writes PNG files straight from the composite
without chroma subsampling. HDR video sources (PQ or HLG) become SDR BT.709
before anything is drawn on them, the way Studio's export turns them: on macOS
VideoToolbox tone-maps every pixel at 10 bits, and the result then takes the
same 1.961 gamma path as any other video. The output is SDR BT.709 with no
mastering display or light level data, and `bit_depth` 10 with hevc keeps the
10 bits through the composite. Every frame is tone-mapped, the first one
included; Studio's AVFoundation export leaves the first HDR frame untouched.
On other systems, or when VideoToolbox is unavailable, HDR sources are
tone-mapped with the broadcast BT.709 curve, with 203-nit reference white and
highlights rolled off up to 1000 nits, which differs from Studio. The result's
`hdr_conversion` says which one ran: `videotoolbox` or `portable`.
Video renders split the frames into segments that render and encode in
parallel and join them into one track. Hardware H.264 and HEVC encode as one
segment, because the shared hardware encoder sets the pace and more segments
only hold more frames in memory. ProRes uses at most two segments. Software
encodes get their segments from the length of the render alone, and the cores
and a quarter of the memory decide how many of them run at once. A video that
Kimoyo encodes in software is therefore the same for any `KIMOYO_THREADS`, the
variable that caps how many threads Kimoyo uses, apart from the creation time
an MP4 or MOV file records.
The sound is mixed while the picture encodes. The result reports the frame
count, the exact frame rate, the duration, the codec, the encoder, the segment
count and the output's sha256.

GIF mode follows Studio's GIF export. Picture i shows the timeline at
i / `gif_fps` seconds, there are ceil(duration x `gif_fps`) pictures, each
shown for 1 / `gif_fps` seconds, and the GIF loops forever unless `play_once`
is set. A canvas wider than `max_width` is shrunk to that width with a
Catmull-Rom filter, its height rounded to keep the shape. On macOS the pictures
go to ImageIO tagged with the timeline's colour space, as Studio's export
hands them over, so the palette, dithering and colour conversion are Apple's.
Elsewhere the pictures are converted to sRGB and quantised with NeuQuant, with
16 of the 256 colours kept for the areas it serves worst, so small patches keep
their colour. The result stays close to the macOS GIF but is not the same bytes.

## Transitions (plan version 2)

A version 2 plan may add `transitions`: dips to black or white over the
finished frame, drawn after the clips and every other layer. Nothing
crossfades between clips. Version 1 plans refuse the field. Each kind is
checked against frames Studio's own export renders, to within 2 code values
per channel.

```json
{
  "version": 2,
  "canvas": { "width": 1920, "height": 1080, "fps": { "num": 30, "den": 1 } },
  "sources": [{ "id": "screen", "path": "recording.mov", "kind": "video" }],
  "clips": [
    { "source": "screen", "start": 0, "end": 30, "in": 0 },
    { "source": "screen", "start": 30, "end": 90, "in": 4 }
  ],
  "transitions": [{ "at": 30, "kind": "fade", "duration": 0.6 }]
}
```

| field | meaning |
|---|---|
| `at` | output frame of the cut the transition sits on, before the timeline's end; one transition per frame |
| `kind` | `fade` dips to black, `flash` to white, `blur` blurs and dips to black, `zoom` zooms in and dips to black |
| `duration` | output seconds, more than 0 and at most 3600; the transition covers `duration / 2` on each side of the cut |

A frame at `t` seconds is inside a transition when `|t - cut| < duration / 2`,
so the frames exactly at either end are untouched. Its intensity is
`1 - |t - cut| / (duration / 2)`, 1 on the cut, and its eased intensity is
`x * x * (3 - 2 * x)` of that. `blur` first blurs the frame with a Gaussian
whose standard deviation is `max(width, height) * 0.025 * eased` pixels,
repeating the edge pixels outwards. Blurs of whole frames and backdrops, and the
shadow and rounded corners of a framed clip, match Studio exactly on macOS, where
Core Image draws them; on Linux and Windows blurs are a true Gaussian, and all of
these can differ slightly.
`zoom` first scales the frame by `1 + 0.2 * eased` about the canvas centre:
every picture is drawn through that view, its Y'CbCr planes sampled between texels the way a GPU does, with weights
rounded to 1/256 and the result to 1/16 of an 8-bit code. Every kind then mixes
the frame with black, or white for `flash`, in linear light, by the plain
intensity. Where two transitions overlap, the one with the earlier cut wins.

Studio asks for 0.2 to 2 seconds and shortens a transition to the shorter of
the two clips it joins: write `duration` as `min(requested, outgoing,
incoming)`, where `outgoing` and `incoming` are the output lengths in seconds of
the Studio clips that end and start at the cut, so a 2 second fade between two
1 second clips is written as `"duration": 1`.

## Cursor and camera (plan version 2)

A version 2 plan may add a `cursor` and a `camera` object; version 1 plans
refuse them. They draw on top of every clip in Studio's order: the pointer,
then the picture-in-picture camera, then the fullscreen camera, then the click
halo, and transitions come after all of them. A `zoom` transition scales them
with the clips: they are drawn in canvas space and that layer is sampled
through the same view, between pixels in linear light. Both follow the clips of the video
source they name, so trims, speed changes and the clip's `rect` and `fit` move
them with the picture, and they draw only on frames where such a clip is shown.

```json
{
  "version": 2,
  "canvas": { "width": 1920, "height": 1080, "fps": { "num": 30, "den": 1 }, "frames": 900 },
  "sources": [
    { "id": "screen", "path": "recording.mov", "kind": "video" },
    { "id": "webcam", "path": "webcam.mov", "kind": "video" }
  ],
  "clips": [{ "source": "screen", "start": 0, "end": 900 }],
  "cursor": {
    "tracks": [{ "source": "screen" }],
    "scale": 1.5,
    "smooth": true,
    "highlight": true
  },
  "camera": {
    "feeds": [
      {
        "source": "webcam",
        "follows": "screen",
        "offset": 0.1,
        "rect": { "x": 1372.8, "y": 685.2, "width": 480, "height": 360 }
      }
    ],
    "mask": { "shape": "rounded", "radius": 30 },
    "mirror": true,
    "shadow": 40,
    "fullscreen": [{ "start": 300, "end": 360 }]
  }
}
```

### cursor

| field | default | meaning |
|---|---|---|
| `tracks` | | one or more `{source, samples_file}`; `source` is a video source id, and each source has at most one track |
| `tracks[].samples_file` | `<video path>.cursor.json` | Studio's cursor samples: `{"samples": [{"timeMs", "cx", "cy", "visible", "interactionType"}]}`, with `cx` and `cy` from 0 to 1 across the source picture |
| `pointer` | true | draw the arrow pointer |
| `scale` | 1 | pointer size, 0.5 to 4; at 1 the pointer is `canvas.width / 1920` of its 64 by 96 sprite at half size |
| `smooth` | false | ease between samples up to 150 ms apart |
| `highlight` | false | draw the amber click halo for 300 ms after a click |

The sample shown is the last one at or before the source time, and the pointer
hides when that sample is more than 150 ms old or is not `visible`, or when it
falls outside the part of the picture a clip shows, its `crop` included. The
pointer and the halo move with the clip's `crop`, `keyframes` and the backdrop's
padding; keyframes neither scale nor turn the pointer itself.

### camera

| field | default | meaning |
|---|---|---|
| `feeds` | | one or more `{source, follows, offset, rect, shrink_on_zoom}` |
| `feeds[].source` | | the camera's video source id |
| `feeds[].follows` | | the screen video source the camera was recorded with; each screen source has at most one feed |
| `feeds[].offset` | 0 | seconds into the screen source where the camera's first frame belongs |
| `feeds[].rect` | | picture-in-picture box `{x, y, width, height}` in canvas pixels, fractions allowed; needed unless `layout` is `none` |
| `feeds[].shrink_on_zoom` | none | `{center: {x, y}, width, margin}` in canvas pixels, all three required: the box shrinks while a zoom is active, see below |
| `layout` | `pip` | `pip` draws the picture-in-picture, `none` only the fullscreen moments |
| `mask` | `{"shape": "rectangle", "radius": 12}` | `shape` is `rectangle`, `rounded`, `circle` or `square`; circle and square cut the centre square of `rect`; `radius` is the rounded corner in percent of the shorter side, 0 to 50 |
| `mirror` | false | flip the camera left to right |
| `shadow` | 0 | drop shadow strength, 0 to 100, blurred by `canvas.width / 70` and moved down by `canvas.height / 100` |
| `fullscreen` | none | `{start, end, ease_in, ease_out, window}` moments where the camera fills the canvas; frames, eases default to a quarter second each side, `window` `{start, end}` limits the moment to those frames |

The camera frame for output frame `n` is the screen clip's source time minus
`offset`, rounded to 1/600 s, then the last camera frame at or before it, held
after the camera ends. Camera pictures convert the way Apple's
`AVAssetImageGenerator` hands them to Core Image: chroma taken from the
top-left of each 2x2 block, Apple's measured Y'CbCr matrix and 8-bit RGB. The
camera's fullscreen fade is a smoothstep, as in Studio.

`shrink_on_zoom` is Studio's "shrink during zoom" camera option. With it the box
is worked out for every frame from the zoom scale `s` of the clip the feed
follows, 1 when no zoom is active, and `rect` only gives its aspect ratio:

- width is `width / sqrt(s)`, and at most what fits the canvas height less
  `margin` above and below; height follows the aspect ratio
- the box is centred on `center`, then moved to stay `margin` inside the canvas

The mask, its rounded corners and the shadow follow the smaller box; the
shadow's blur and offset and the fullscreen moments do not change. From Studio's
settings, `center` is the canvas size times `cx` and `cy`, `width` is the canvas
width times the camera size, and `margin` is the shorter canvas side times the
camera margin.

## Clip effects and Display P3 (plan version 2)

A version 2 clip may add `crop`, `keyframes`, `grade` and `background`, and the
canvas may set `color` to `display-p3`; version 1 plans refuse them. A clip
with any of these is placed the way Studio places a clip: the cropped picture
is scaled into its `rect` by its `fit`, centred, then scaled, rotated and moved
about its centre by the keyframes, and drawn between pixels in linear light. A
picture that leaves part of the canvas free fades out over one source pixel at
its edges; one that covers the canvas does not.

```json
{
  "version": 2,
  "canvas": { "width": 1920, "height": 1080, "fps": { "num": 30, "den": 1 }, "frames": 120, "color": "display-p3" },
  "sources": [{ "id": "screen", "path": "recording.mov", "kind": "video" }],
  "clips": [
    {
      "source": "screen",
      "start": 0,
      "end": 120,
      "crop": { "x": 0.1, "y": 0, "width": 0.8, "height": 1 },
      "keyframes": [
        { "time": 0, "scale": 0.8 },
        { "time": 2, "scale": 1, "x": 0.05, "rotation": 5, "ease": "smooth" }
      ],
      "grade": { "exposure": 0.3, "contrast": 1.1, "saturation": 1.2 },
      "background": { "fit": "fill", "blur": 65 }
    }
  ]
}
```

| field | default | meaning |
|---|---|---|
| `crop` | none | `{x, y, width, height}` from 0 to 1 of the source picture, from its top-left corner; sides at least 0.01 and inside the picture |
| `keyframes` | none | `{time, scale, x, y, rotation, ease}` with strictly increasing `time` |
| `keyframes[].time` | | seconds on the clip's source clock: `in` plus the seconds since the clip's `start`, not scaled by `speed` |
| `keyframes[].scale` | 1 | size relative to the fitted picture, more than 0 and at most 100 |
| `keyframes[].x`, `keyframes[].y` | 0 | move by this fraction of the canvas width to the right and of the canvas height downwards, -100 to 100 |
| `keyframes[].rotation` | 0 | degrees counter-clockwise about the picture centre, -36000 to 36000 |
| `keyframes[].ease` | `linear` | `linear` or `smooth` (a smoothstep) for the stretch to the next keyframe |
| `grade.exposure` | 0 | stops, -10 to 10, applied in linear light |
| `grade.brightness` | 0 | -1 to 1 |
| `grade.contrast` | 1 | 0 to 4 |
| `grade.saturation` | 1 | 0 to 4, at most 3 with `ffmpeg709` |
| `grade.mode` | `native` | `native` grades the clip like Core Image's `CIColorControls` in linear light; `ffmpeg709` runs FFmpeg's `eq` filter in 8-bit fixed point BT.709 Y'CbCr over the whole composited frame, as Studio does |
| `grade.domain` | `srgb` | with `ffmpeg709`: `srgb` grades sRGB-encoded values, `bt709` BT.709-encoded values, `bt709-to-srgb` encodes with BT.709 and decodes with sRGB |
| `background` | none | draws the clip's own picture behind it: `{fit, blur}`, `fit` is `fill` (default) or `fit`, `blur` the Gaussian radius 0 to 1000 for a 1920 wide canvas (default 65), applied to sRGB-encoded values |

Before the first keyframe the clip holds the first one, after the last it holds
the last. Exposure always applies; brightness, contrast and saturation apply in
the clip with `native` and to the finished frame with `ffmpeg709`, before the
cursor, camera and transitions. The `eq` filter rounds each encoded channel to
8 bits first, so a value that lands exactly halfway between two codes can round
the other way from Studio's GPU export, which the grade can turn into a few code
values. That is rare, about one pixel in 150,000 inside the picture and one in
100 along a picture edge that fades out between two pixels.

Pictures used as clips, image annotations or wallpaper are converted from their
color profile (sRGB when they have none) straight to the canvas's color space,
one channel clipped at a time as Studio does. On a `display-p3` canvas, Display
P3 pictures keep colors that sRGB cannot hold.

With `canvas.color` `display-p3` every frame is converted from BT.709 to Display
P3 primaries in linear light and stored with the sRGB transfer. Videos are
tagged with colour primaries 12 (P3-D65), transfer 13 (sRGB) and matrix 1
(BT.709), limited range, in both the H.264 VUI and the `colr` box, and PNG
frames carry a `cICP` chunk 12, 13, 0, 1. Like Studio's export, each source
video frame is first converted to a Display P3 4:2:0 picture (P3-D65
primaries, sRGB transfer, BT.709 matrix) and then decoded with the sRGB curve.
On macOS Kimoyo makes that conversion with VideoToolbox, the same converter
AVFoundation uses, so Display P3 frames match Studio's; on other systems it
converts in linear light instead, and frames differ from Studio's at sharp
colour edges. A Mac where VideoToolbox refuses the conversion, such as a
virtual machine without the scaler, also converts in linear light and says so
in `warnings`. A 10-bit or 12-bit ProRes render always converts in linear light,
because Studio's conversion goes through 8 bits. The result's
`display_p3_conversion` is `videotoolbox` or
`portable`.

## Sound at other speeds (plan version 2)

In a version 2 plan a clip whose `speed` is not 1 keeps its sound, and an
`audio` entry may set `speed`. The sound is time-stretched with its pitch kept,
the way Studio's export renders a speed slice: the whole source sound is
stretched once per speed and the clip plays the part of it that lines up with
its `in`, so a sound starting at source second `in` begins `in / speed` seconds
into the stretched sound. On macOS the stretch is Apple's spectral time-pitch
algorithm, read through AVFoundation exactly as Studio reads it, so the levels
and pitch match Studio's, including the slight pitch and level drift that
algorithm shows at fast speeds. Apple's algorithm is not bit-stable where it
flushes at the end of its input, so Studio's renders of the last part of a
stretched source differ a little from run to run. Kimoyo stretches the sound
followed by at least a second of silence and keeps the stretched sound's own
length, so the flush lands in the silence and every run gives the same
result, one of the results Studio gives. On Linux and Windows the stretch is
Kimoyo's own WSOLA, the one `audio-tempo` uses.

## Backdrop (plan version 2)

A version 2 plan may add a `backdrop`: the picture behind the clips, with
padding, rounded corners and a drop shadow on every clip, the way Studio frames
a recording. Version 1 plans refuse it.

```json
{
  "version": 2,
  "canvas": { "width": 1920, "height": 1080, "fps": { "num": 30, "den": 1 }, "frames": 900, "background": "#7A2CF0" },
  "sources": [
    { "id": "screen", "path": "recording.mov", "kind": "video" },
    { "id": "paper", "path": "wallpaper.png", "kind": "image" }
  ],
  "clips": [{ "source": "screen", "start": 0, "end": 900 }],
  "backdrop": { "padding": 8, "radius": 12, "shadow": 40, "gradient": "#7654C4" }
}
```

| field | default | meaning |
|---|---|---|
| `padding` | 0 | percent of the clip's `rect` left free on each side, 0 to 25: the fitted picture is scaled by `1 - 2 * padding / 100` about its centre |
| `radius` | 0 | corner radius as a percent of the drawn picture's shorter side, 0 to 50 |
| `shadow` | 0 | drop shadow opacity in percent, 0 to 100: the corner-rounded shape in black, Gaussian blurred by the canvas width / 70 and moved down by the canvas height / 100 |
| `gradient` | none | sRGB end colour of a linear gradient from `canvas.background` at the top-left corner to this colour at the bottom-right, mixed in linear light |
| `wallpaper` | none | id of a `kind: image` source that fills the canvas: scaled to cover it and centred, sampled bilinearly in linear light, in 12-bit steps like a GPU, with the pixels at the edge of the canvas repeated |
| `blur` | 0 | Gaussian blur of the backdrop in linear light, as Studio's background blur: the radius in pixels for a 1920 wide canvas, 0 to 1000, scaled with the canvas width |

Without `gradient` or `wallpaper` the backdrop is `canvas.background`; a plan
sets at most one of the two. Every clip of a plan with a backdrop is placed the
way clip effects place it, and the clip's cursor follows the padding. With a
`radius` or `shadow`, the clip is cut to the rounded rectangle around its drawn
picture, grown to whole pixels, with soft edges, after the shadow is laid on the backdrop. Studio
centres a wallpaper using the size of its scaled picture rounded up to whole
pixels, and so does Kimoyo; when less than one pixel of the scaled picture falls
outside the canvas, both sample its sRGB values instead. A padded clip whose
edge falls between pixels gets Core Image's soft edge: the edge pixel takes the coverage of the nearest source
pixel, and its colour is scaled by that coverage in the video's gamma before it
turns linear, which darkens the edge the way Studio's export does.

## Zooms (plan version 2)

A version 2 plan may add `zooms`: stretches of the timeline where every clip is
magnified about a focus point, the way Studio's zoom regions are. Version 1
plans refuse the field. The canvas background stays put; only the clips move.
Every case is checked against frames Studio's own export renders, to within 2
code values per channel.

```json
{
  "version": 2,
  "canvas": {
    "width": 1920, "height": 1080, "fps": { "num": 30, "den": 1 },
    "background": "#101014"
  },
  "sources": [{ "id": "screen", "path": "recording.mov", "kind": "video" }],
  "clips": [
    {
      "source": "screen", "start": 0, "end": 300,
      "rect": { "x": 192, "y": 108, "width": 1536, "height": 864 }
    }
  ],
  "zooms": [
    { "start": 30, "end": 120, "scale": 1.8, "focus": { "x": 0.3, "y": 0.3 } },
    { "start": 126, "end": 210, "scale": 2.2, "focus": { "x": 0.7, "y": 0.7 } },
    { "start": 240, "end": 290, "scale": 1.5, "follow_cursor": true }
  ]
}
```

| field | meaning |
|---|---|
| `start`, `end` | output frames; `start` before `end`, `end` at most the timeline's length |
| `scale` | magnification, from 1 to 16; Studio's depths 1 to 6 are 1.25, 1.5, 1.8, 2.2, 3.5 and 5 |
| `focus` | `{x, y}`, each from 0 to 1, the point of the clip's picture to zoom into, from its top-left corner; the centre by default |
| `follow_cursor` | when true the focus is the recorded cursor of the clip's video instead, falling back to `focus` where there is no sample |

Times are in milliseconds of output time, `frame * 1000 * den / num`. A zoom
eases in over `ramp = min(250, (end - start) / 4)` milliseconds on each side of
its start and eases out the same way around its end: inside a ramp the scale
and the focus move from the whole picture (scale 1, focus at the centre) to the
zoom's by `x * x * (3 - 2 * x)` of the fraction of the ramp gone by. Two zooms
are connected when the gap between the first's end and the next's start is at
most the sum of their ramps; connected zooms skip the return to the whole
picture and glide from one to the next between `end - ramp` of the first and
`start + ramp` of the next. Zooms are taken in order of `start`, and the first
one a frame falls in, counting ramps, wins.

The zoom moves the focus point of each clip's picture to the centre of the
rectangle the picture fills unzoomed, and scales the picture about it by
`scale` on top of its fitted size. Nothing keeps the picture inside its
rectangle or the canvas, so a focus near an edge shows the background beside
the picture, and a padded clip spills over its padding. While a zoom is
changing the picture, each clip is drawn from its full-size decoded frame
through that transform, its Y'CbCr planes sampled between texels the way a GPU
does, with weights rounded to 1/256 and the result to 1/16 of an 8-bit code. A
picture edge that falls inside the canvas fades out over one texel, as if the
picture were transparent beyond it, with the fade applied to the encoded colour
before it is linearized, as Core Image does; an edge on or past the canvas
border is cut hard.

`follow_cursor` reads the samples file of the plan's `cursor` track for the
clip's source when there is one, and otherwise `<video>.cursor.json` next to
the clip's video, the file
Edith's recorder writes (`{"samples": [{"timeMs", "cx", "cy", "visible",
"interactionType"}]}` with `cx` and `cy` from 0 to 1 of the frame). A frame
takes the latest sample at or before its source time, ignoring samples older
than 150 milliseconds, with no smoothing. Without the file, or without a fresh
sample, the zoom keeps its `focus`.

To write Studio's zoom regions, turn `startMs` and `endMs` into output frames
(`ms * num / (1000 * den)`), the depth into `scale` from the table above,
`focus.cx` and `focus.cy` into `focus`, and `focusMode: "auto"` into
`follow_cursor: true`. Studio's padding of
`p` percent is a clip `rect` inset by `p` percent of the canvas on every side.

A clip with `crop`, `keyframes`, `grade` or `background`, and every clip of a
plan with a `backdrop`, zooms through its own placement: the zoom moves the
anchor of the keyframed scale and rotation from the picture centre to the focus
and multiplies the scale, as Studio's export does, and the picture is drawn with
the soft edges of clip effects.

The cursor pointer and the click halo follow the zoom: their positions go
through the same transform as the clip they belong to, and the pointer is drawn
`scale` times larger, while the halo keeps its size. The picture-in-picture and
fullscreen camera stay outside the zoom, at their own place and size, unless the
feed sets `shrink_on_zoom`. A `zoom` transition still scales
everything, zoomed clips included, after the zoom.

## Annotations (plan version 2)

A version 2 plan may add `annotations`: captions, text, blurred or pixelated
boxes, pictures and arrows drawn over the finished frame in plan order, after
the cursor and camera and before transitions. Version 1 plans refuse the field.
Each kind is checked against frames Studio's own export renders, to within 2
code values per channel.

```json
{
  "version": 2,
  "canvas": { "width": 1920, "height": 1080, "fps": { "num": 30, "den": 1 }, "frames": 90 },
  "sources": [
    { "id": "screen", "path": "recording.mov", "kind": "video" },
    { "id": "logo", "path": "logo.png", "kind": "image" }
  ],
  "clips": [{ "source": "screen", "start": 0, "end": 90 }],
  "annotations": [
    { "start": 9, "end": 52, "text": { "content": "Hello", "highlight": true } },
    { "start": 0, "end": 90, "position": { "x": 75, "y": 30 }, "size": { "width": 25, "height": 16 }, "blur": { "mode": "mosaic", "amount": 16 } },
    { "start": 0, "end": 90, "position": { "x": 75, "y": 75 }, "image": { "source": "logo" } },
    { "start": 0, "end": 90, "position": { "x": 30, "y": 75 }, "arrow": { "color": "#34B27B" } }
  ]
}
```

| field | default | meaning |
|---|---|---|
| `start`, `end` | | output frames; drawn on `start` up to, not including, `end`. Studio also shows an annotation on the frame at its `endMs`, so its span is `start` = the first frame at or after `startMs` and `end` = the last frame at or before `endMs`, plus 1 |
| `position` | `{"x": 50, "y": 80}` | centre of the annotation's box in percent of the canvas width and height, from the top-left corner |
| `size` | `{"width": 30, "height": 20}` | the box in percent of the canvas width and height |
| `text`, `blur`, `image`, `arrow` | | exactly one of them, below |

### text

| field | default | meaning |
|---|---|---|
| `content` | | the text, at most 10000 characters |
| `color` | `#ffffff` | text colour |
| `background` | none | fills the box with this colour behind the text |
| `font_size` | 32 | size for a 1280 pixel wide canvas, at least 12 pixels once scaled |
| `highlight` | false | colours the current word amber; the words advance evenly from the first frame to the last |
| `words` | none | with `highlight`, `[{start, end}]` fractions of the caption's time for each word, as Studio's `captionWords` |
| `style` | none | a styled caption, below; replaces the fields above except `content` |

Text is Helvetica Neue Bold laid out by Core Text from the top-left of the box,
inset 6 pixels across and 2 down, and wraps inside it. The text picture is the
box's size in whole pixels, so it can sit a fraction of a pixel off the box,
the way Studio places it.

A `style` lays a caption out on a reference canvas and scales it to the output:

| field | default | meaning |
|---|---|---|
| `canvas_width`, `canvas_height` | 2160, 3840 | the reference canvas, 2 to 16384 |
| `font_family`, `font_style` | `Arial`, `Bold Italic` | an installed font; the style compares without case, spaces or hyphens |
| `font_size`, `line_advance` | 104, 150 | reference pixels |
| `alignment` | `center` | `left`, `center` or `right` about `x` |
| `anchor` | `top` | `top`, `center` or `bottom` about `y` |
| `metrics` | `typographic` | `font-bounds` places glyphs on whole-pixel advances without kerning or ligatures |
| `x`, `y`, `width` | 1080, 2780, 2000 | reference pixels; the caption must fit the reference canvas |
| `fill` | `#ffffff` | CSS colour, alpha allowed |
| `outline` | none | `{width, color}`, stroked around the glyphs |
| `shadow` | none | `{x, y, blur, stroke_width, color, stroke_color}`, blurred with a Gaussian of `blur` reference pixels |
| `gradient` | none | `{start_y, end_y, stops: [{location, color}]}`, a vertical ramp across the whole canvas, 2 to 16 stops from 0 to 1 |

The caption is rasterised once at the output size and blended over the frame
in sRGB-encoded values, as Studio does.

### blur, image and arrow

| field | default | meaning |
|---|---|---|
| `blur.mode` | `gaussian` | `gaussian` blurs the frame under the box, `mosaic` pixelates it in blocks aligned to the point 150, 150 from the bottom-left corner; both cover the box up to the edge of the frame, treating the outermost pixels as if they carried on past it |
| `blur.amount` | 16 | the Gaussian's radius or the block size in pixels, 0 to 1000; a mosaic needs at least 1 |
| `image.source` | | an image source id, stretched to fill the box |
| `arrow.color` | `#34B27B` | a right-pointing arrow across the box's middle, `max(2, canvas.width / 300)` pixels wide |

On macOS, text, captions and arrows are drawn by Core Text and Core Graphics,
the way Studio draws them. Elsewhere Kimoyo draws them with its bundled Geist
Bold font and its own line drawing. Text has the size, spacing and line breaks
Core Text gives that font, so the shapes are close but not the same pixels. If
a `text` box is too low for even its first line, Studio and macOS draw nothing,
while Kimoyo elsewhere still draws that line.
