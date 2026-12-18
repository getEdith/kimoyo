# Timeline preview

`kimoyo timeline-preview` plays a [timeline plan](timeline-plan.md) for a video
editor. The editor starts it as a child process, one per open timeline, and
drives it with JSON lines on stdin. Kimoyo decodes, composites with the same
code as `timeline-render`, mixes the sound, plays it and runs the clock. The
editor shows the frames it is handed and moves its playhead from the clock.

It runs on macOS and Linux. Sound output needs macOS; elsewhere open the
session with `"audio": {"device": "none"}`.

## Session

- The first line Kimoyo writes is
  `{"event":"hello","protocol":1,"kimoyo":"<version>","capabilities":[...]}`.
  Refuse a protocol number you don't know.
- Every command carries an `id` you pick. The reply echoes it:
  `{"id":7,"ok":true,...}` or
  `{"id":7,"error":{"kind":"invalid|unsupported|failed","message":"..."}}`.
  Events have no `id`.
- Closing stdin, or sending `close`, stops the sound, removes the frame file
  and ends the process.

## Commands

| Command | Fields | Reply |
| --- | --- | --- |
| `open` | `plan` or `plan_file`, `preview` `{max_width, max_height}` (default 1280 x 1280), `audio` `{device: "default" or "none"}` | `{frames, fps: {num, den}, width, height, ring: {path, slots, slot_bytes, header_bytes}}` |
| `update` | `plan` or `plan_file` (a full replacement) | `{frames, changed: [[first, last], ...]}`: the frame ranges whose pictures or sound differ |
| `seek` | `frame`, `exact` (default true) | `{frame, exact}` once a picture for that frame is in the ring |
| `play` | `rate` (0.25 to 4, default 1), `from` (optional frame) | `{frame}` |
| `pause` | | `{frame}`: the frame on screen |
| `loop` | `range` `[first, last]` or `null` | `{}` |
| `volume` | `gain_db` (-60 to 12), `mute` | `{}` |
| `still` | `frame`, `width` and `height` (16 to 8192), `output` (a PNG file) | `{path}`: one frame at any size without moving the playhead, matching `timeline-render` pixel for pixel |
| `release` | `slot` | none: you have finished with a ring slot |
| `close` | | `{}` |

A plan that fails validation leaves the session on the old plan. A burst of
seeks only renders the last one; the others are answered with
`"superseded": true`.

## Events

| Event | Fields | Meaning |
| --- | --- | --- |
| `frame` | `slot`, `frame`, `sequence`, `presented_at`, `exact` | A picture is ready in `slot`. While playing, `presented_at` (host time, ns) is when it belongs on screen. |
| `clock` | `frame`, `seconds`, `host_time`, `rate`, `playing` | About 30 times a second while playing, and at every change. A frame at `t` seconds belongs on screen at `host_time + (t - seconds) / rate`. |
| `ended` | `frame` | Playback reached the end of the timeline or loop. |
| `waiting` / `resumed` | `frame` | Decoding fell behind and the sound paused rather than drift. |
| `error` | `error` | A failure outside any command. The session stays open. |

## Scrubbing

`seek` with `exact: false` answers fast: every video layer shows its nearest
earlier keyframe, which costs one decode per layer, and the `frame` event says
`"exact": false`. Once no command has arrived for 120 ms, the exact frame
follows as another `frame` event. A frame shown exactly before is answered
from a cache of composited frames (up to 256 MB), and `update` keeps the
cached frames outside its `changed` ranges.

## The frame ring

`ring.path` is a file of `slots` slots of `slot_bytes` each, in a folder only
the current user can read, removed when the session ends. Map it read-only.
Each slot starts with a 64-byte header, little-endian:

| Bytes | Field |
| --- | --- |
| 0 to 3 | magic `KMYR` |
| 4 to 7 | protocol |
| 8 to 15 | sequence |
| 16 to 23 | frame |
| 24 to 27 | width |
| 28 to 31 | height |
| 32 to 35 | stride in bytes |
| 36 to 39 | pixel format: 1 is BGRA 8-bit, opaque, BT.709 |
| 40 to 43 | ready flag |

The pixels follow the header. Kimoyo writes only into slots you have released,
so the slot named in the latest `frame` event stays yours until you send
`release`. If you stop releasing, Kimoyo waits.

Pictures are composited at the preview size from `open`. HDR video (PQ or
HLG) is tone-mapped to SDR, as in `timeline-render`.

## Sound and the clock

Sound is the plan's mix at 48 kHz stereo, time-stretched with the pitch kept
at rates other than 1. With an output device, the clock follows the samples
the device has played, and video follows the clock. With `"device": "none"`
or a plan without sound, the clock is the host's monotonic clock.

## Example

```bash
printf '%s\n' \
  '{"id":1,"command":"open","plan_file":"plan.json","audio":{"device":"none"}}' \
  '{"id":2,"command":"seek","frame":120}' \
  '{"id":3,"command":"close"}' | kimoyo timeline-preview
```
