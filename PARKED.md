# Parked: VideoToolbox as the default encoder for natural video

This branch adds `speed=auto` as the default. On macOS, when a media engine is available, auto samples the first frame of up to five segments after shaping and runs the encoder's screen test on each sample. If any sample looks like a screen, the whole file stays on the balanced software encoder. Otherwise it encodes with VideoToolbox, and if that hardware encode fails, it reruns the file in software.

The branch is parked. Streaming B-frames (Studio's `perf/encoder-streaming-b`, 44cedd0) closed most of the gap, so hardware no longer beats software on most natural video.

## Measurements (M4 Pro, #84 corpus, best/high/medium/low)

BD-rate of auto (VideoToolbox) against streaming-B software:

| clip | BD-rate | encode time |
|---|---|---|
| camera-grain | -29.3% | 0.31x |
| camera-motion | +3.6% | 0.45x |
| animation | +6.1% | 0.57x |
| screen-scroll | 0.0% (stays on software, byte-identical) | about 1x |
| screen-static | 0.0% (stays on software, byte-identical) | about 1x |

At the default `high`, hardware output sizes differ from software because the VideoToolbox quality mapping was calibrated against pre-B software:

| clip | hardware | software |
|---|---|---|
| animation | 9.8 MB, 42.5 dB | 6.8 MB, 40.0 dB |
| camera-grain | 37.8 MB | 30.3 MB |
| camera-motion | 4.0 MB | 4.9 MB |

Other checks:

- The full test suite passes (891 tests).
- AVFoundation reads every frame of all nine test outputs.
- A 48-minute screen recording stays on software, and its output is byte-identical to `speed=balanced` once the mvhd, tkhd and mdhd creation and modification times are zeroed. Those times differ on every run.

## Measuring hardware output

VideoToolbox output is tagged BT.709 limited range, while the corpus sources are untagged. ffmpeg's `psnr` filter then converts one input and reports hardware PSNR about 15 dB low (28.7 dB instead of 43.7 dB on camera-motion). `scripts/quality.py` uses that filter. The local ffmpeg build has no `setparams` filter to neutralise the tags.

These numbers come from a different method: decode both files to raw `yuv420p` with no conversion, then run `psnr` on the two raw streams. Software output gives the same value either way.

## Follow-ups

1. Recalibrate `videotoolbox::quality` so that each quality level matches streaming-B software PSNR. Default sizes would then stay comparable, at about +4 to 6% BD on motion and animation, with encodes about 2x faster.
2. Narrow auto to pick hardware only for grain-like content (`FrameSignals::grain_signature`), where it wins by -29% BD and encodes about 3x faster. Everything else would stay on software.
