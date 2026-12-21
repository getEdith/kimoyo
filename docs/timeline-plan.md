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

### sources

Every clip names a source by `id`. `kind` is `video`, `image` or `audio`.
Video sources use their first video track, display-oriented, and their first
sound track when a clip plays their sound. Any file `video-inspector` or
`audio-inspector` reads can be a source.

### clips

Clips are drawn in plan order, so a later clip covers an earlier one where they
overlap. A clip is shown on frames `start` up to, not including, `end`.

| field | default | meaning |
|---|---|---|
| `source` | | a video or image source id |
| `start`, `end` | | output frames |
| `in` | 0 | source second shown on the clip's first frame |
| `speed` | 1 | source seconds per output second, 0.0625 to 16 |
| `fit` | `fit` | `fit` shows the whole picture inside `rect`, `fill` covers `rect` and crops the middle, `stretch` scales to `rect` |
| `rect` | whole canvas | `{x, y, width, height}`; may reach past the canvas edges, up to 32768 pixels away |
| `opacity` | 1 | 0 to 1 |
| `fade_in`, `fade_out` | 0 | frames over which opacity ramps from and to zero; the clip's sound fades with it |
| `gain_db` | 0 | gain for the clip's own sound, -60 to 30 dB |
| `mute` | false | leave the clip's own sound out |

The source frame for output frame `n` is the last source frame whose
presentation time is at or before `in + (n - start) * den / num * speed`, so a
slow or held clip repeats frames rather than blending them.

### audio

Sound clips play on top of the clips' own sound and are mixed to 48 kHz stereo.

| field | default | meaning |
|---|---|---|
| `source` | | an audio or video source id |
| `start` | | output frame the sound starts on, before the timeline's end |
| `in` | 0 | source second to start from |
| `duration` | rest of the source | seconds to play, at most 172800 |
| `gain_db` | 0 | -60 to 30 dB |
| `fade_in`, `fade_out` | 0 | seconds; `fade_out` needs `duration` |

## Outputs

| `mode` | writes | notes |
|---|---|---|
| `video` | `.mp4` or `.mov` with AAC sound | `codec` is h264, hevc or prores (hevc and prores through VideoToolbox on macOS), `speed` picks the encoder effort or `hardware`, `quality` the picture quality, `bitrate` the AAC bitrate, `start_frame`/`end_frame` a range |
| `frames` | `frame-NNNNNN.png` in the `output` folder | `frames` lists the frame numbers |
| `audio` | `.wav` (24-bit) or `.m4a` (AAC) | `start_frame`/`end_frame` a range |

Colour follows Apple's ITU-R 709 convention on every platform, so a plan
renders the same pixels as a Core Image export of the same edit: video is read
as BT.709 limited-range Y'CbCr with chroma interpolated from the centre of each
2x2 block, and the 709 transfer is a 1.961 gamma, not the broadcast BT.709
curve, that turns into a straight line of slope 1/16 below code value 14, the
way Apple's colour management limits the curve's slope near black. Values that
Y'CbCr puts below zero stay negative through blends instead of clipping to
black. Frames where every picture is opaque are copied as Y'CbCr.
Frames with any fade or partial opacity are blended in linear light, the way
Core Image blends, then encoded back with the same gamma. Colours in a plan,
such as `background`, are sRGB and are converted to that gamma, so `#101014`
comes out as 17, 17, 20. Frames mode writes PNG files straight from the composite
without chroma subsampling. HDR video sources (PQ or HLG) are tone-mapped to
SDR with the broadcast BT.709 curve, with 203-nit reference white and
highlights rolled off up to 1000 nits, so they look right in the 8-bit output.
Video renders split the frames into segments that render and encode in
parallel and join them into one track. Hardware H.264 and HEVC encode as one
segment, because the shared hardware encoder sets the pace and more segments
only hold more frames in memory. ProRes uses at most two segments. Software
encodes use as many segments as the cores and a quarter of the memory allow.
The sound is mixed while the picture encodes. The result reports the frame
count, the exact frame rate, the duration, the codec, the encoder, the segment
count and the output's sha256.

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
averaged over each pixel and repeating the edge pixels outwards. Core Image
works out blurs wider than about 2 pixels on smaller copies of the frame, so
the two can differ by a code value, and by a few more on canvases wide enough
for radii past about 13 pixels. `zoom` first scales the frame by
`1 + 0.2 * eased` about the canvas centre: every picture is drawn through that
view, its Y'CbCr planes sampled between texels the way a GPU does, with weights
rounded to 1/256. Every kind then mixes the frame with black, or white for
`flash`, in linear light, by the plain intensity. Where two transitions
overlap, the one with the earlier cut wins.

Studio asks for 0.2 to 2 seconds and shortens a transition to the shorter of
the two clips it joins: write `duration` as `min(requested, outgoing,
incoming)`, where `outgoing` and `incoming` are the output lengths in seconds of
the Studio clips that end and start at the cut, so a 2 second fade between two
1 second clips is written as `"duration": 1`.

## Not in version 1

Clip sound at a speed other than 1, keyframed transforms, zooms, cursor and
webcam layers, captions and other annotations, transitions other than clip
fades (see plan version 2 above), colour grading, rounded corners and shadows, and GIF output. Each arrives as
optional fields, so version 1 plans keep rendering the same way.
