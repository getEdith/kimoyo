# Audio and video

62 tools.

- [`audio-bpm`](#audio-bpm): Estimate the tempo of music in beats per minute
- [`audio-channels`](#audio-channels): Mix to mono, duplicate to stereo, swap left and right, or extract one channel
- [`audio-converter`](#audio-converter): Convert audio or a video's soundtrack between WAV, FLAC, AIFF, MP3, AAC (M4A), Opus and Ogg Vorbis, with a bitrate for lossy output, optionally resampled or remixed to mono or stereo; to trim, fade or copy a video's soundtrack without re-encoding, use extract-audio
- [`audio-denoise`](#audio-denoise): Reduce steady background noise like hiss, hum and fan noise with a spectral noise gate that learns the noise floor
- [`audio-fade`](#audio-fade): Add a fade-in and/or fade-out to an audio file
- [`audio-filter`](#audio-filter): Filter or equalize audio: low-pass, high-pass, band-pass, notch, peaking and shelving EQ
- [`audio-inspector`](#audio-inspector): Show an audio file's format, codec, duration, sample rate, channels, bit depth, bitrate, peak, true peak, RMS, loudness, loudness range and tags; `measure` false gives a fast header-only probe
- [`audio-joiner`](#audio-joiner): Join several audio files into one, with gaps or crossfades, resampling to a common rate
- [`audio-loop`](#audio-loop): Repeat audio a number of times or until it fills a length, with optional gaps
- [`audio-mix`](#audio-mix): Mix several audio files on top of each other, with a gain and start time for each
- [`audio-peaks`](#audio-peaks): Measure waveform peak data of an audio file: the min, max and optionally RMS of every bin, mixed or per channel, as JSON or a little-endian f32 or i16 file, with sample-exact bins for drawing timelines
- [`audio-pitch`](#audio-pitch): Shift the pitch of audio by semitones while keeping its length
- [`audio-silence-detect`](#audio-silence-detect): Find the silent stretches of a recording and report where each starts and ends
- [`audio-spectrogram`](#audio-spectrogram): Render a spectrogram PNG and find the dominant frequency and its musical note
- [`audio-speed`](#audio-speed): Speed up or slow down audio like a tape: pitch follows the speed
- [`audio-split`](#audio-split): Split audio into parts of a fixed length, or at every pause
- [`audio-tags`](#audio-tags): Read, write or clear the tags of MP3 (ID3v2), M4A/AAC (iTunes), FLAC, Ogg Vorbis, Opus, WAV, AIFF and WavPack files: title, artist, album, year, track, genre, comment and cover art
- [`audio-tempo`](#audio-tempo): Change the tempo of audio while keeping its pitch (WSOLA time-stretch)
- [`audio-to-video`](#audio-to-video): Turn an audio file into an MP4 video with a still picture or a moving waveform
- [`audio-trimmer`](#audio-trimmer): Cut a section out of an audio file by start and end time, with optional fades
- [`audio-volume`](#audio-volume): Make audio louder or quieter by a gain in dB, with optional fades
- [`audio-waveform`](#audio-waveform): Render a waveform image (PNG, SVG, QOI, PNM or farbfeld) of an audio file
- [`binaural-beats`](#binaural-beats): Generate stereo binaural beats: slightly different tones in each ear
- [`dtmf-generator`](#dtmf-generator): Generate telephone keypad (DTMF) tones for a number; a comma is a half-second pause
- [`extract-audio`](#extract-audio): Extract the audio from an MP4, MOV, MKV, WebM or AVI video as WAV, FLAC, AIFF, MP3, AAC (M4A), Opus or Ogg Vorbis, copying the original stream when it already has that codec
- [`frequency-sweep`](#frequency-sweep): Generate a sine sweep gliding between two frequencies, to test speakers and hearing
- [`images-to-video`](#images-to-video): Make a slideshow MP4 from pictures, with crossfades and optional music
- [`metronome`](#metronome): Generate an accurate metronome click track with accented downbeats, 30 to 260 BPM
- [`mute-video`](#mute-video): Remove the audio from a video (MP4, MOV, MKV, WebM, AVI) losslessly into MP4 or MOV, without re-encoding
- [`noise-generator`](#noise-generator): Generate white, pink or brown noise for focus, sleep or acoustic testing
- [`normalize-audio`](#normalize-audio): Set the level so the loudest peak or the integrated loudness (LUFS) hits a target, or even out the loudness over time
- [`remove-silence`](#remove-silence): Cut long pauses and silent starts and ends out of audio
- [`reverse-audio`](#reverse-audio): Reverse audio so it plays backwards
- [`timeline-render`](#timeline-render): Render an edit plan of video, picture and sound clips laid out on a timeline into a video, still frames or the mixed sound
- [`tone-generator`](#tone-generator): Generate a sine, square, sawtooth or triangle tone at any frequency
- [`video-add-audio`](#video-add-audio): Put an audio file on a video, replacing its sound or mixed with it; the picture is copied
- [`video-adjust`](#video-adjust): Change a video's brightness, contrast, saturation and gamma, and re-encode it as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source, where everything up to SDR white changes as it would in SDR
- [`video-compress`](#video-compress): Shrink a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) by re-encoding it as H.264, or HEVC on macOS, at a lower quality or bitrate, optionally at a smaller size
- [`video-concat`](#video-concat): Join videos end to end into MP4 or MOV: losslessly when every file shares the same codecs and encoding settings, or re-encoded to H.264 (HEVC Main 10 when a clip is 10-bit or HDR) and AAC so any clips fit together
- [`video-converter`](#video-converter): Convert a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV) to H.264 MP4 or MOV (copying the audio losslessly, or re-encoding it to AAC when an MP4 cannot hold it), HEVC MP4 or MOV and ProRes MOV on macOS, AV1 WebM with Opus sound, H.264 or AV1 MKV, AVI with MP3 sound (H.264 without reordered frames at a constant rate, or the original stream when it is already MPEG-4 Part 2 or Motion JPEG; very old players may not open H.264 in AVI), or an animated GIF or WebP
- [`video-crop`](#video-crop): Crop a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) to a rectangle or an aspect ratio (1:1, 9:16, 4:5, 16:9) and re-encode it as H.264 MP4, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source
- [`video-denoise`](#video-denoise): Clean up grain and sensor noise in a video with a spatial and temporal denoiser that keeps edges, and re-encode it as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source
- [`video-fade`](#video-fade): Fade a video's picture in from black and out to black, fade its sound in and out at the sound's own ends, and re-encode it as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source
- [`video-fps`](#video-fps): Change a video's frame rate by repeating or dropping frames, keeping its length and sound; the video is re-encoded as H.264, with an HDR (PQ or HLG) picture tone-mapped to SDR (BT.709)
- [`video-frames`](#video-frames): Save frames of a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) as PNG, JPEG, WebP, QOI, PNM or farbfeld images: every N seconds, at given times, or every Nth frame
- [`video-inspector`](#video-inspector): Show a video's (MP4, MOV, MKV, WebM, AVI, MPEG-TS, MPEG-PS) duration, tracks, codecs, resolution, frame rate (also as a fraction), bitrate, rotation, creation time, pixel format, bit depth, chroma subsampling, colour primaries, transfer, matrix, range, HDR and its mastering display and light levels; audio-only files are read from their headers without decoding
- [`video-loop`](#video-loop): Repeat a video several times end to end, losslessly into MP4 or MOV
- [`video-mux`](#video-mux): Put one file's picture and another file's sound together without re-encoding either: every packet, its timing, the encoder delay and the end padding are copied as they are
- [`video-remux`](#video-remux): Rewrap a video into MP4 or MOV without re-encoding: H.264 or HEVC from MPEG-TS (.ts, .m2ts, .mts), MKV, WebM or another MP4/MOV, with its audio copied
- [`video-repair`](#video-repair): Repair an MP4 or MOV recording that will not open because it was cut off by a crash, a full disk or a dropped connection: copies every complete frame into a new MP4 or MOV, rebuilding a missing index from the H.264 or HEVC video and AAC sound, without re-encoding
- [`video-resize`](#video-resize): Scale a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) to a new width, height or percentage and re-encode it as H.264 MP4, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source
- [`video-reverse`](#video-reverse): Play a video backwards, re-encoded to H.264 MP4, with its sound reversed too; an HDR (PQ or HLG) picture is tone-mapped to SDR (BT.709)
- [`video-rotate`](#video-rotate): Rotate or mirror a video (MP4 or MOV output): losslessly by setting its display matrix, or by turning the pixels themselves and re-encoding as H.264, or as HEVC Main 10 for a 10-bit or HDR source
- [`video-speed`](#video-speed): Speed up or slow down a video (MP4 or MOV output) by rescaling its timestamps, re-encoding only when the frame rate would pass `max_fps` or `upright` is set; the audio is time-stretched with its pitch kept
- [`video-split`](#video-split): Split a video into parts of a fixed length or a set number of parts, losslessly into MP4 or MOV
- [`video-stabilize`](#video-stabilize): Smooth out shaky handheld video: measures the camera's motion, smooths its path and moves each frame back onto it, like FFmpeg's deshake and vidstab; the video is re-encoded as H.264, with an HDR (PQ or HLG) picture tone-mapped to SDR (BT.709)
- [`video-subtitles`](#video-subtitles): Burn SRT or WebVTT captions into a video's picture, or add them as a soft mov\_text subtitle track; burned video is H.264, or HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source, with white at SDR white
- [`video-thumbnails`](#video-thumbnails): Make a contact sheet: a grid of evenly spaced frames from a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE), with their times
- [`video-to-gif`](#video-to-gif): Turn a clip of a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) into an animated GIF with an optimized palette, dithering and frame differencing
- [`video-trim`](#video-trim): Cut a clip out of a video (MP4, MOV, MKV, WebM, AVI) into MP4 or MOV, losslessly without re-encoding, or re-encoded upright with even dimensions
- [`video-volume`](#video-volume): Make a video's sound louder or quieter; the picture is copied and the audio re-encoded to AAC
- [`video-watermark`](#video-watermark): Burn a text or image watermark into every frame of a video, re-encoded as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source, where white is drawn at SDR white rather than at peak brightness

## audio-bpm

Estimate the tempo of music in beats per minute

Estimate the tempo of a click track:

```bash
kimoyo audio-bpm click.wav
```

Search a narrow tempo range:

```bash
kimoyo audio-bpm click.wav --min-bpm 90 --max-bpm 150
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-bpm",
  "arguments": {
    "input": "click.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `min_bpm` | number, 30 to 300 | no | `70` | Slowest tempo to consider |
| `max_bpm` | number, 30 to 300 | no | `180` | Fastest tempo to consider |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `bpm-detector`, `tempo-detector`.

## audio-channels

Mix to mono, duplicate to stereo, swap left and right, or extract one channel

Stereo to mono:

```bash
kimoyo audio-channels voice.wav --mode mono -o out/mono.wav
```

Mono to stereo:

```bash
kimoyo audio-channels intro.wav --mode stereo -o out/stereo.wav
```

Swap left and right:

```bash
kimoyo audio-channels voice.wav --mode swap -o out/swapped.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-channels",
  "arguments": {
    "input": "voice.wav",
    "mode": "mono",
    "output": "out/mono.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `mode` | one of: mono, left, right, stereo, swap | yes |  | mono mixes all channels, left/right keep one channel as mono, stereo makes dual-mono stereo, swap exchanges left and right |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `stereo-to-mono`, `mono-to-stereo`, `swap-channels`, `extract-left-channel`, `extract-right-channel`.

## audio-converter

Convert audio or a video's soundtrack between WAV, FLAC, AIFF, MP3, AAC (M4A), Opus and Ogg Vorbis, with a bitrate for lossy output, optionally resampled or remixed to mono or stereo; to trim, fade or copy a video's soundtrack without re-encoding, use extract-audio

WAV to FLAC:

```bash
kimoyo audio-converter voice.wav -o out/voice.flac
```

Resample to 22.05 kHz mono:

```bash
kimoyo audio-converter voice.wav --rate 22050 --channels mono -o out/small.wav
```

24-bit AIFF:

```bash
kimoyo audio-converter intro.wav --format aiff --bits 24 -o out/intro.aiff
```

Convert to MP3 at 128 kbps:

```bash
kimoyo audio-converter voice.wav --bitrate 128 -o out/voice.mp3
```

Convert to AAC in M4A:

```bash
kimoyo audio-converter voice.wav --format aac -o out/voice.m4a
```

Convert to Opus:

```bash
kimoyo audio-converter voice.wav -o out/voice.opus
```

Apple Lossless (ALAC):

```bash
kimoyo audio-converter voice.wav --format alac -o out/voice-lossless.m4a
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-converter",
  "arguments": {
    "input": "voice.wav",
    "output": "out/voice.flac"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `rate` | integer, 8000 to 192000 | no |  | Output sample rate in Hz; defaults to the source rate |
| `channels` | one of: keep, mono, stereo | no | `keep` | Channel layout of the output |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `audio-to-wav`, `mp3-to-wav`, `m4a-to-wav`, `ogg-to-wav`, `flac-to-wav`, `aiff-to-wav`, `wav-to-flac`, `audio-to-flac`, `opus-to-wav`, `convert-to-mp3`, `audio-to-mp3`, `wav-to-mp3`, `flac-to-mp3`, `m4a-to-mp3`, `ogg-to-mp3`, `audio-to-aac`, `audio-to-m4a`, `audio-to-alac`, `flac-to-alac`, `caf-to-wav`, `wav-to-m4a`, `mp3-to-m4a`, `audio-to-opus`, `wav-to-opus`, `audio-to-ogg`, `wav-to-ogg`, `compress-audio`, `audio-resampler`.

## audio-denoise

Reduce steady background noise like hiss, hum and fan noise with a spectral noise gate that learns the noise floor

Lower hiss by 20 dB:

```bash
kimoyo audio-denoise voice.wav -o out/clean.wav
```

Strong cleanup with a rumble cut:

```bash
kimoyo audio-denoise intro.wav --reduction-db 30 --highpass-hz 80 -o out/clean.flac
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-denoise",
  "arguments": {
    "input": "voice.wav",
    "output": "out/clean.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `reduction_db` | number, 1 to 60 | no | `20` | How far to lower the noise, in dB; speech and music above the noise floor are kept |
| `noise_floor_db` | number, -100 to -10 | no |  | Assume a fixed noise floor at this level in dBFS instead of measuring it from the quiet parts; levels follow FFmpeg afftdn's nf |
| `highpass_hz` | number, 0 to 1000 | no | `0` | Also cut rumble below this frequency in Hz; 0 keeps the low end |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `reduce-audio-noise`, `remove-background-noise`, `noise-reduction`, `denoise-audio`.

## audio-fade

Add a fade-in and/or fade-out to an audio file

Fade in and out:

```bash
kimoyo audio-fade voice.wav --fade-in 0.5 --fade-out 1 -o out/faded.wav
```

Equal-power fade-out:

```bash
kimoyo audio-fade intro.wav --fade-out 0.5 --curve equal-power -o out/fade-out.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-fade",
  "arguments": {
    "input": "voice.wav",
    "fade_in": 0.5,
    "fade_out": 1,
    "output": "out/faded.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds |
| `curve` | one of: linear, equal-power, exponential, logarithmic | no | `linear` | Fade shape |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `fade-in-audio`, `fade-out-audio`.

## audio-filter

Filter or equalize audio: low-pass, high-pass, band-pass, notch, peaking and shelving EQ

Remove rumble below 120 Hz:

```bash
kimoyo audio-filter voice.wav --mode highpass --frequency 120 --stages 2 -o out/clean.wav
```

Muffle everything above 800 Hz:

```bash
kimoyo audio-filter intro.wav --mode lowpass --frequency 800 -o out/muffled.flac
```

Boost the bass by 6 dB:

```bash
kimoyo audio-filter voice.wav --mode lowshelf --frequency 200 --gain-db 6 -o out/bass.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-filter",
  "arguments": {
    "input": "voice.wav",
    "mode": "highpass",
    "frequency": 120,
    "stages": 2,
    "output": "out/clean.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `mode` | one of: lowpass, highpass, bandpass, notch, peak, lowshelf, highshelf | yes |  | Filter type; peak and the shelves boost or cut by `gain_db` |
| `frequency` | number, 10 to 96000 | no | `1000` | Cutoff or center frequency in Hz; below half the sample rate |
| `q` | number, 0.1 to 20 | no | `0.707` | Resonance (Q); 0.707 is flat, higher is narrower |
| `gain_db` | number, -30 to 30 | no | `0` | Boost (positive) or cut (negative) in dB for peak and shelf modes |
| `stages` | integer, 1 to 8 | no | `1` | Run the filter this many times for a steeper slope (12 dB per octave each) |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `low-pass-filter`, `high-pass-filter`, `band-pass-filter`, `notch-filter`, `audio-equalizer`, `bass-boost`, `treble-boost`.

## audio-inspector

Show an audio file's format, codec, duration, sample rate, channels, bit depth, bitrate, peak, true peak, RMS, loudness, loudness range and tags; `measure` false gives a fast header-only probe

Inspect a WAV file:

```bash
kimoyo audio-inspector voice.wav
```

Inspect a mono recording:

```bash
kimoyo audio-inspector intro.wav
```

Fast probe without measuring:

```bash
kimoyo audio-inspector voice.wav --measure=false
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-inspector",
  "arguments": {
    "input": "voice.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `measure` | boolean | no | `true` | Decode the whole file to measure peak, true peak, RMS, loudness, loudness range and clipping; false skips that pass for a fast probe that reads only the format, duration and tags |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `audio-info`, `audio-metadata`, `audio-analyzer`, `loudness-meter`.

## audio-joiner

Join several audio files into one, with gaps or crossfades, resampling to a common rate

Join with a half-second gap:

```bash
kimoyo audio-joiner voice.wav intro.wav --gap 0.5 -o out/joined.wav
```

Crossfade into the next file:

```bash
kimoyo audio-joiner voice.wav intro.wav --crossfade 0.5 -o out/crossfaded.flac
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-joiner",
  "arguments": {
    "input": [
      "voice.wav",
      "intro.wav"
    ],
    "gap": 0.5,
    "output": "out/joined.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 2 to 100 paths to existing files | yes |  | Audio files to join, in order |
| `gap` | number, 0 to 60 | no | `0` | Silence between files in seconds |
| `crossfade` | number, 0 to 30 | no | `0` | Overlap between files in seconds, with an equal-power crossfade |
| `rate` | integer, 8000 to 192000 | no |  | Output sample rate in Hz; defaults to the highest input rate |
| `channels` | one of: keep, mono, stereo | no | `keep` | Channel layout of the output; keep uses the most channels of any input |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `audio-merger`, `merge-audio`, `mp3-joiner`.

## audio-loop

Repeat audio a number of times or until it fills a length, with optional gaps

Play a clip three times:

```bash
kimoyo audio-loop intro.wav --times 3 -o out/looped.wav
```

Fill ten seconds with half-second gaps:

```bash
kimoyo audio-loop intro.wav --duration 10 --gap 0.5 -o out/bed.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-loop",
  "arguments": {
    "input": "intro.wav",
    "times": 3,
    "output": "out/looped.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `times` | integer, 2 to 1000 | no |  | How many times to play it in total |
| `duration` | number, 0.01 to 86400 | no |  | Fill this many seconds instead, cutting the last repeat |
| `gap` | number, 0 to 60 | no | `0` | Silence between repeats in seconds |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `loop-audio`, `audio-repeat`.

## audio-mix

Mix several audio files on top of each other, with a gain and start time for each

Lay a voice over a quieter tone:

```bash
kimoyo audio-mix voice.wav intro.wav --gains -6 0 -o out/mix.wav
```

Start the second file after one second:

```bash
kimoyo audio-mix voice.wav intro.wav --offsets 0 1 -o out/later.wav
```

Stop when the shortest input ends:

```bash
kimoyo audio-mix voice.wav intro.wav --length shortest --channels mono -o out/short.flac
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-mix",
  "arguments": {
    "input": [
      "voice.wav",
      "intro.wav"
    ],
    "gains": [
      "-6",
      "0"
    ],
    "output": "out/mix.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 2 to 16 paths to existing files | yes |  | Audio files to mix |
| `gains` | list of 1 to 16 strings | no |  | Gain in dB for each input, in order, like 0,-12 |
| `offsets` | list of 1 to 16 strings | no |  | Start time in seconds for each input, in order, like 0,2.5 |
| `length` | one of: longest, shortest, first | no | `longest` | End with the longest input, the shortest, or the first |
| `rate` | integer, 8000 to 192000 | no |  | Output sample rate in Hz; defaults to the highest input rate |
| `channels` | one of: keep, mono, stereo | no | `keep` | Channel layout of the output; keep uses the most channels of any input |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `audio-overlay`, `mix-audio`, `add-background-music`.

## audio-peaks

Measure waveform peak data of an audio file: the min, max and optionally RMS of every bin, mixed or per channel, as JSON or a little-endian f32 or i16 file, with sample-exact bins for drawing timelines

Peaks of the whole file in 200 bins:

```bash
kimoyo audio-peaks voice.wav --bins 200
```

100 bins per second per channel with RMS, saved as JSON:

```bash
kimoyo audio-peaks voice.wav --per-second 100 --channels separate --rms -o out/peaks.json
```

Binary f32 peaks for a timeline:

```bash
kimoyo audio-peaks intro.wav --per-second 50 --format f32 -o out/peaks.f32
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-peaks",
  "arguments": {
    "input": "voice.wav",
    "bins": 200
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `bins` | integer, 1 to 10000000 | no |  | Number of bins covering the whole file; 2000 when neither `bins` nor `per_second` is given |
| `per_second` | number, 0.01 to 192000 | no |  | Bins per second of audio, for example 100; bin i covers frames floor(i\*rate/per\_second) up to floor((i+1)\*rate/per\_second); not with `bins` |
| `channels` | one of: mixed, separate | no | `mixed` | One mixed lane that averages the channels, or one lane per channel |
| `rms` | boolean | no | `false` | Also measure the RMS of every bin |
| `format` | one of: json, f32, i16 | no | `json` | json returns the peaks inline or writes them as JSON; f32 and i16 write a little-endian binary file |
| `output` | output path | no |  | Output file (.json, or .f32, .i16, .bin or .raw for the binary formats), or a folder; required for f32 and i16, and without it JSON is returned inline |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `waveform-data`, `audio-envelope`, `waveform-peaks`.

## audio-pitch

Shift the pitch of audio by semitones while keeping its length

One octave up, same length:

```bash
kimoyo audio-pitch intro.wav --semitones 12 -o out/octave.wav
```

Three semitones down:

```bash
kimoyo audio-pitch voice.wav --semitones -3 -o out/lower.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-pitch",
  "arguments": {
    "input": "intro.wav",
    "semitones": 12,
    "output": "out/octave.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `semitones` | number, -24 to 24 | yes |  | Pitch shift in semitones; 12 is one octave up |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pitch-shifter`, `change-pitch`.

## audio-silence-detect

Find the silent stretches of a recording and report where each starts and ends

Find pauses of half a second or more:

```bash
kimoyo audio-silence-detect voice.wav
```

Only report long pauses:

```bash
kimoyo audio-silence-detect voice.wav --min-silence 2
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-silence-detect",
  "arguments": {
    "input": "voice.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `threshold_db` | number, -90 to -10 | no | `-45` | Level below which audio counts as silence, in dBFS |
| `min_silence` | number, 0.05 to 60 | no | `0.5` | Shortest pause that counts, in seconds |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `silence-detector`, `detect-silence`.

## audio-spectrogram

Render a spectrogram PNG and find the dominant frequency and its musical note

Spectrogram and dominant note:

```bash
kimoyo audio-spectrogram intro.wav -o out/spectrogram.png
```

Linear axis with the viridis palette:

```bash
kimoyo audio-spectrogram voice.wav --fft-size 2048 --scale linear --palette viridis -o out/linear.png
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-spectrogram",
  "arguments": {
    "input": "intro.wav",
    "output": "out/spectrogram.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `width` | integer, 100 to 8000 | no | `1200` | Image width in pixels |
| `height` | integer, 64 to 4000 | no | `512` | Image height in pixels |
| `fft_size` | one of: 512, 1024, 2048, 4096, 8192 | no | `4096` | FFT window size in samples; larger sizes resolve frequencies more finely |
| `scale` | one of: log, linear | no | `log` | Frequency axis |
| `min_freq` | number, 0 to 20000 | no | `20` | Lowest frequency shown in Hz |
| `max_freq` | number, 100 to 96000 | no |  | Highest frequency shown in Hz; defaults to half the sample rate |
| `range_db` | number, 30 to 150 | no | `90` | Dynamic range shown, in dB below the loudest point |
| `palette` | one of: magma, viridis, gray | no | `magma` | Color palette |
| `output` | output path | no |  | Output PNG file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `spectrogram`, `pitch-detector`, `frequency-analyzer`.

## audio-speed

Speed up or slow down audio like a tape: pitch follows the speed

Twice as fast:

```bash
kimoyo audio-speed voice.wav --speed 2 -o out/fast.wav
```

Half speed, an octave lower:

```bash
kimoyo audio-speed intro.wav --speed 0.5 -o out/slow.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-speed",
  "arguments": {
    "input": "voice.wav",
    "speed": 2,
    "output": "out/fast.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `speed` | number, 0.25 to 4 | yes |  | Speed factor; 2 is twice as fast and an octave higher |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `change-audio-speed`, `nightcore`, `slowed-audio`.

## audio-split

Split audio into parts of a fixed length, or at every pause

Cut into one-second parts:

```bash
kimoyo audio-split voice.wav --segment 1 -o out/parts
```

Split at every pause:

```bash
kimoyo audio-split voice.wav --mode silence -o out/phrases
```

Split into FLAC parts:

```bash
kimoyo audio-split intro.wav --segment 0.25 --format flac -o out/flac-parts
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-split",
  "arguments": {
    "input": "voice.wav",
    "segment": 1,
    "output": "out/parts"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `mode` | one of: time, silence | no | `time` | time cuts every `segment` seconds; silence cuts at each pause and drops it |
| `segment` | number, 0.1 to 86400 | no | `60` | Length of each part in seconds (time mode) |
| `threshold_db` | number, -90 to -10 | no | `-45` | Level below which audio counts as silence, in dBFS |
| `min_silence` | number, 0.05 to 60 | no | `0.5` | Shortest pause that counts, in seconds |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Folder for the parts (default: a new folder beside the input) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `audio-splitter`, `split-audio-by-silence`.

## audio-tags

Read, write or clear the tags of MP3 (ID3v2), M4A/AAC (iTunes), FLAC, Ogg Vorbis, Opus, WAV, AIFF and WavPack files: title, artist, album, year, track, genre, comment and cover art

Read the tags:

```bash
kimoyo audio-tags voice.wav
```

Set title, artist and year:

```bash
kimoyo audio-tags voice.wav --title Morning --artist Kimoyo --year 2024 -o out/tagged.wav
```

Strip every tag:

```bash
kimoyo audio-tags voice.wav --clear -o out/clean.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-tags",
  "arguments": {
    "input": "voice.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: MP3, M4A/AAC, FLAC, Ogg Vorbis, Opus, WAV, AIFF, WavPack or APE |
| `title` | text, 0 to 1000 characters | no |  | Title; an empty string removes it |
| `artist` | text, 0 to 1000 characters | no |  | Artist; an empty string removes it |
| `album` | text, 0 to 1000 characters | no |  | Album; an empty string removes it |
| `album_artist` | text, 0 to 1000 characters | no |  | Album artist; an empty string removes it |
| `genre` | text, 0 to 200 characters | no |  | Genre; an empty string removes it |
| `comment` | text, 0 to 4000 characters | no |  | Comment; an empty string removes it |
| `year` | integer, 0 to 9999 | no |  | Release year; 0 removes it |
| `track` | integer, 0 to 9999 | no |  | Track number; 0 removes it |
| `track_total` | integer, 0 to 9999 | no |  | Number of tracks on the release; 0 removes it |
| `cover` | path to an existing file | no |  | JPEG, PNG, GIF or BMP image to embed as the front cover, replacing the current one |
| `remove_cover` | boolean | no | `false` | Remove every embedded picture |
| `clear` | boolean | no | `false` | Remove every existing tag and picture before writing the given fields |
| `in_place` | boolean | no | `false` | Change the input file itself instead of writing a tagged copy |
| `output` | output path | no |  | Output audio file, or a folder; defaults to a copy named after the input with -tagged |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `id3-editor`, `mp3-tag-editor`, `music-tagger`, `audio-metadata-editor`, `id3-tags`, `add-album-art`, `clear-audio-tags`.

## audio-tempo

Change the tempo of audio while keeping its pitch (WSOLA time-stretch)

30% faster, same pitch:

```bash
kimoyo audio-tempo voice.wav --tempo 1.3 -o out/faster.wav
```

Slow down to 80%:

```bash
kimoyo audio-tempo intro.wav --tempo 0.8 -o out/slower.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-tempo",
  "arguments": {
    "input": "voice.wav",
    "tempo": 1.3,
    "output": "out/faster.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `tempo` | number, 0.25 to 4 | yes |  | Tempo factor; 1.5 is 50% faster, 0.75 is 25% slower |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `change-tempo`, `time-stretch`.

## audio-to-video

Turn an audio file into an MP4 video with a still picture or a moving waveform

Make a video from a song and a cover:

```bash
kimoyo audio-to-video voice.wav --image photo.png -o out/song.mp4
```

A moving waveform for a podcast clip:

```bash
kimoyo audio-to-video voice.wav --width 1280 --height 720 --color '#D97757' -o out/wave.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-to-video",
  "arguments": {
    "input": "voice.wav",
    "image": "photo.png",
    "output": "out/song.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file |
| `image` | path to an existing file | no |  | Picture to show for the whole video; without it the video shows a moving waveform |
| `width` | integer, 64 to 3840 | no | `1280` | Video width in pixels; a picture keeps its shape within it |
| `height` | integer, 64 to 3840 | no |  | Video height in pixels; a picture is fitted inside width x height with black bars, and a waveform video defaults to 16:9 |
| `fps` | integer, 1 to 60 | no |  | Frames per second; defaults to 2 with a picture and 25 for a waveform |
| `wave` | one of: bars, line | no | `bars` | bars draws a centred bar per column like FFmpeg's showwaves cline mode; line draws the sound as a line |
| `color` | text, 3 to 40 characters | no | `#D97757` | Waveform color, any CSS color |
| `background` | text, 3 to 40 characters | no | `#111114` | Color behind the waveform, any CSS color |
| `bitrate` | integer, 32 to 320 | no | `160` | AAC bitrate in kbps for the new audio |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `audio-to-mp4`, `podcast-to-video`, `audio-waveform-video`.

## audio-trimmer

Cut a section out of an audio file by start and end time, with optional fades

Keep one second from 0.5 s:

```bash
kimoyo audio-trimmer voice.wav --start 0.5 --end 1.5 -o out/clip.wav
```

Half a second with fades, as FLAC:

```bash
kimoyo audio-trimmer voice.wav --start 1 --duration 0.5 --fade-in 0.1 --fade-out 0.1 -o out/clip.flac
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-trimmer",
  "arguments": {
    "input": "voice.wav",
    "start": 0.5,
    "end": 1.5,
    "output": "out/clip.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `start` | number, 0 to 86400 | no | `0` | Start time in seconds |
| `end` | number, 0.001 to 86400 | no |  | End time in seconds; defaults to the end of the file |
| `duration` | number, 0.001 to 86400 | no |  | Length to keep in seconds, instead of `end` |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds |
| `curve` | one of: linear, equal-power, exponential, logarithmic | no | `linear` | Fade shape |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `audio-cutter`, `trim-audio`, `mp3-cutter`, `ringtone-maker`.

## audio-volume

Make audio louder or quieter by a gain in dB, with optional fades

Make it 6 dB quieter:

```bash
kimoyo audio-volume voice.wav --gain-db -6 -o out/quieter.wav
```

Boost with a short fade-in:

```bash
kimoyo audio-volume intro.wav --gain-db 3 --fade-in 0.2 -o out/louder.flac
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-volume",
  "arguments": {
    "input": "voice.wav",
    "gain_db": -6,
    "output": "out/quieter.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `gain_db` | number, -60 to 40 | yes |  | Gain in decibels; negative values make it quieter |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds |
| `curve` | one of: linear, equal-power, exponential, logarithmic | no | `linear` | Fade shape |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `change-audio-volume`, `volume-booster`, `audio-gain`.

## audio-waveform

Render a waveform image (PNG, SVG, QOI, PNM or farbfeld) of an audio file

Waveform PNG:

```bash
kimoyo audio-waveform voice.wav -o out/waveform.png
```

One lane per channel as SVG:

```bash
kimoyo audio-waveform voice.wav --channels separate -o out/waveform.svg
```

Small transparent thumbnail:

```bash
kimoyo audio-waveform intro.wav --width 600 --height 120 --color '#e11d48' --background transparent -o out/thumb.png
```

Transparent QOI for a decoder-free preview:

```bash
kimoyo audio-waveform intro.wav --width 400 --height 80 --background transparent -o out/waveform.qoi
```

Over MCP (`run_tool`):

```json
{
  "name": "audio-waveform",
  "arguments": {
    "input": "voice.wav",
    "output": "out/waveform.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `format` | one of: png, svg, qoi, pnm, farbfeld | no |  | Image format; defaults to the output file's extension, otherwise PNG; qoi and farbfeld keep a transparent background, pnm (binary P6) flattens it onto white |
| `width` | integer, 100 to 10000 | no | `1800` | Image width in pixels |
| `height` | integer, 40 to 4000 | no | `280` | Image height in pixels |
| `color` | text, 3 to 40 characters | no | `#4f46e5` | Waveform color, any CSS color |
| `background` | text, 3 to 40 characters | no | `#ffffff` | Background color, any CSS color or `transparent` |
| `channels` | one of: mixed, separate | no | `mixed` | Draw one mixed waveform or one lane per channel |
| `output` | output path | no |  | Output image file (.png, .svg, .qoi, .ppm or .ff), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `waveform-generator`, `waveform-image`, `audio-waveform-svg`.

## binaural-beats

Generate stereo binaural beats: slightly different tones in each ear

10 Hz alpha beat:

```bash
kimoyo binaural-beats --base-freq 200 --beat-freq 10 --duration 10 --fade 1 -o out/alpha.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "binaural-beats",
  "arguments": {
    "base_freq": 200,
    "beat_freq": 10,
    "duration": 10,
    "fade": 1,
    "output": "out/alpha.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `base_freq` | number, 20 to 1500 | no | `200` | Carrier frequency in Hz, centered between the ears |
| `beat_freq` | number, 0.5 to 40 | no | `10` | Beat frequency in Hz: the difference between left and right |
| `duration` | number, 1 to 3600 | no | `60` | Length in seconds |
| `volume_db` | number, -60 to 0 | no | `-6` | Peak level in dBFS |
| `fade` | number, 0 to 60 | no | `2` | Fade-in and fade-out length in seconds |
| `rate` | integer, 8000 to 192000 | no | `44100` | Sample rate in Hz |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## dtmf-generator

Generate telephone keypad (DTMF) tones for a number; a comma is a half-second pause

Dial a number:

```bash
kimoyo dtmf-generator --digits 5550123 -o out/dial.wav
```

Pauses and star codes:

```bash
kimoyo dtmf-generator --digits '*67,,5550123#' --tone 0.1 --gap 0.05 -o out/code.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "dtmf-generator",
  "arguments": {
    "digits": "5550123",
    "output": "out/dial.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `digits` | text, 1 to 200 characters | yes |  | Keys to dial: 0-9, \*, #, A-D, and commas for pauses |
| `tone` | number, 0.04 to 2 | no | `0.15` | Length of each tone in seconds |
| `gap` | number, 0.02 to 2 | no | `0.1` | Silence between tones in seconds |
| `volume_db` | number, -60 to 0 | no | `-6` | Peak level in dBFS |
| `rate` | integer, 8000 to 192000 | no | `44100` | Sample rate in Hz |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `dtmf-tones`.

## extract-audio

Extract the audio from an MP4, MOV, MKV, WebM or AVI video as WAV, FLAC, AIFF, MP3, AAC (M4A), Opus or Ogg Vorbis, copying the original stream when it already has that codec

Soundtrack to WAV:

```bash
kimoyo extract-audio clip.mov -o out/soundtrack.wav
```

One second as FLAC:

```bash
kimoyo extract-audio clip.mov --format flac --start 1 --end 2 -o out/middle.flac
```

Soundtrack to AIFF with fades:

```bash
kimoyo extract-audio clip.mov --fade-in 0.5 --fade-out 0.5 -o out/soundtrack.aiff
```

Over MCP (`run_tool`):

```json
{
  "name": "extract-audio",
  "arguments": {
    "input": "clip.mov",
    "output": "out/soundtrack.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, MKV, WebM or AVI |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format; m4a/aac, mp3 and opus copy the original audio without re-encoding when the video already holds AAC, MP3 or Opus and no fades or bitrate are asked for, everything else is decoded and encoded; alac writes Apple Lossless; defaults to the output extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `start` | number, 0 to 86400 | no | `0` | Start time in seconds |
| `end` | number, 0.001 to 86400 | no |  | End time in seconds; defaults to the end |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds (forces re-encoding) |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds (forces re-encoding) |
| `channels` | one of: keep, mono, stereo | no | `keep` | Channel layout of the output; mono or stereo downmixes surround sound (forces re-encoding) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `video-to-audio`, `mp4-to-wav`, `mp4-to-m4a`, `video-to-wav`, `video-to-mp3`, `mp4-to-mp3`, `mkv-to-mp3`, `webm-to-mp3`, `webm-to-opus`, `mkv-to-wav`, `avi-to-wav`.

## frequency-sweep

Generate a sine sweep gliding between two frequencies, to test speakers and hearing

Five-second log sweep:

```bash
kimoyo frequency-sweep --start-freq 20 --end-freq 20000 --duration 5 -o out/sweep.wav
```

Linear downward sweep:

```bash
kimoyo frequency-sweep --start-freq 2000 --end-freq 200 --duration 2 --curve linear -o out/down.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "frequency-sweep",
  "arguments": {
    "start_freq": 20,
    "end_freq": 20000,
    "duration": 5,
    "output": "out/sweep.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `start_freq` | number, 1 to 96000 | no | `20` | Starting frequency in Hz |
| `end_freq` | number, 1 to 96000 | no | `20000` | Ending frequency in Hz |
| `duration` | number, 0.1 to 3600 | no | `10` | Length in seconds |
| `curve` | one of: log, linear | no | `log` | Linear sweeps evenly in Hz, log evenly in octaves |
| `volume_db` | number, -60 to 0 | no | `-6` | Peak level in dBFS |
| `fade` | number, 0 to 10 | no | `0.01` | Fade-in and fade-out length in seconds |
| `rate` | integer, 8000 to 192000 | no | `44100` | Sample rate in Hz |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `sine-sweep`, `chirp-generator`.

## images-to-video

Make a slideshow MP4 from pictures, with crossfades and optional music

Three photos with crossfades:

```bash
kimoyo images-to-video photo.png photo.png photo.png --seconds 1.5 --width 1280 --height 720 -o out/slideshow.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "images-to-video",
  "arguments": {
    "input": [
      "photo.png",
      "photo.png",
      "photo.png"
    ],
    "seconds": 1.5,
    "width": 1280,
    "height": 720,
    "output": "out/slideshow.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Pictures, shown in this order |
| `seconds` | number, 0.5 to 60 | no | `3` | How long each picture stays on screen, in seconds |
| `crossfade` | number, 0 to 10 | no |  | Crossfade length in seconds; 0 cuts straight between pictures. Defaults to a third of each picture's time, at most 1 second |
| `width` | integer, 64 to 3840 | no | `1920` | Video width in pixels |
| `height` | integer, 64 to 3840 | no | `1080` | Video height in pixels |
| `fit` | one of: fit, fill | no | `fit` | fit shows each whole picture on the background; fill crops it to fill the frame |
| `background` | text, 1 to 32 characters | no | `#000000` | Color behind fitted pictures, as a name or hex code |
| `audio` | path to an existing file | no |  | Music to play under the pictures; padded or trimmed to fit and faded out at the end |
| `fps` | integer, 1 to 60 | no | `30` | Frames per second |
| `bitrate` | integer, 32 to 320 | no | `192` | AAC bitrate in kbps for the music |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `slideshow`, `photos-to-video`.

## metronome

Generate an accurate metronome click track with accented downbeats, 30 to 260 BPM

Four bars at 120 BPM:

```bash
kimoyo metronome --bpm 120 --bars 4 -o out/click.wav
```

Waltz click without accents:

```bash
kimoyo metronome --bpm 90 --beats-per-bar 3 --duration 4 --no-accent -o out/waltz.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "metronome",
  "arguments": {
    "bpm": 120,
    "bars": 4,
    "output": "out/click.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `bpm` | number, 30 to 260 | no | `120` | Tempo in beats per minute |
| `beats_per_bar` | integer, 1 to 16 | no | `4` | Beats in each bar; the first is accented |
| `duration` | number, 1 to 3600 | no | `30` | Length in seconds, unless `bars` is given |
| `bars` | integer, 1 to 2000 | no |  | Number of bars, instead of `duration` |
| `no_accent` | boolean | no | `false` | Make every click the same |
| `volume_db` | number, -60 to 0 | no | `-6` | Peak level in dBFS |
| `rate` | integer, 8000 to 192000 | no | `44100` | Sample rate in Hz |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `click-track`, `online-metronome`.

## mute-video

Remove the audio from a video (MP4, MOV, MKV, WebM, AVI) losslessly into MP4 or MOV, without re-encoding

Remove the soundtrack:

```bash
kimoyo mute-video clip.mov -o out/silent.mov
```

Over MCP (`run_tool`):

```json
{
  "name": "mute-video",
  "arguments": {
    "input": "clip.mov",
    "output": "out/silent.mov"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `remove-audio-from-video`, `silent-video`.

## noise-generator

Generate white, pink or brown noise for focus, sleep or acoustic testing

Reproducible pink noise:

```bash
kimoyo noise-generator --color pink --duration 3 --seed 7 -o out/pink.wav
```

Mono brown noise at 48 kHz:

```bash
kimoyo noise-generator --color brown --duration 2 --channels mono --rate 48000 -o out/brown.flac
```

Over MCP (`run_tool`):

```json
{
  "name": "noise-generator",
  "arguments": {
    "color": "pink",
    "duration": 3,
    "seed": 7,
    "output": "out/pink.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `color` | one of: white, pink, brown | no | `white` | Noise color |
| `duration` | number, 0.01 to 3600 | no | `30` | Length in seconds |
| `volume_db` | number, -60 to 0 | no | `-6` | Peak level in dBFS |
| `channels` | one of: mono, stereo | no | `stereo` | Mono, or independent noise in each stereo channel |
| `seed` | integer, 0 to 4294967295 | no |  | Random seed for a reproducible result |
| `rate` | integer, 8000 to 192000 | no | `44100` | Sample rate in Hz |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `white-noise`, `pink-noise`, `brown-noise`.

## normalize-audio

Set the level so the loudest peak or the integrated loudness (LUFS) hits a target, or even out the loudness over time

Peak to -1 dBFS:

```bash
kimoyo normalize-audio voice.wav -o out/normalized.wav
```

Loudness to -16 LUFS:

```bash
kimoyo normalize-audio voice.wav --mode loudness --target-lufs -16 -o out/podcast.wav
```

Even out a recording at -16 LUFS:

```bash
kimoyo normalize-audio voice.wav --mode dynamic --target-lufs -16 --range-lu 11 --ceiling-db -1.5 -o out/even.wav
```

Hold -9 LUFS under a -9 dBTP limiter:

```bash
kimoyo normalize-audio voice.wav --mode loudness --target-lufs -9 --ceiling-db -9 --peak true --limit --bits 24 -o out/master.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "normalize-audio",
  "arguments": {
    "input": "voice.wav",
    "output": "out/normalized.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `mode` | one of: peak, loudness, dynamic | no | `peak` | Normalize the sample peak, the EBU R128 integrated loudness with one gain, or the loudness over time with a gain that follows the program (dynamic) |
| `target_db` | number, -60 to 0 | no | `-1` | Peak target in dBFS (peak mode) |
| `target_lufs` | number, -60 to -5 | no | `-14` | Loudness target in LUFS (loudness and dynamic modes) |
| `range_lu` | number, 1 to 50 | no | `11` | Loudness range kept in dynamic mode, in LU: stretches louder or quieter than half of it around the target are pulled back |
| `ceiling_db` | number, -20 to 0 | no | `-1` | Highest allowed peak in loudness mode, in dBFS (or dBTP with peak: true); the gain is reduced to respect it unless `limit` is set |
| `peak` | one of: sample, true | no | `sample` | What the ceiling measures: the sample peak, or the true peak between samples (4x oversampled, as EBU R128 does) |
| `limit` | boolean | no | `false` | Keep the loudness target and run a true-peak limiter at the ceiling instead of lowering the gain |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `audio-normalizer`, `loudness-normalizer`, `lufs-normalizer`.

## remove-silence

Cut long pauses and silent starts and ends out of audio

Cut pauses longer than half a second:

```bash
kimoyo remove-silence voice.wav -o out/tight.wav
```

Only cut pauses of a second or more:

```bash
kimoyo remove-silence voice.wav --min-silence 1 -o out/kept.wav
```

Only trim the silent start and end:

```bash
kimoyo remove-silence voice.wav --cut ends -o out/ends.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "remove-silence",
  "arguments": {
    "input": "voice.wav",
    "output": "out/tight.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `threshold_db` | number, -90 to -10 | no | `-45` | Level below which audio counts as silence, in dBFS |
| `min_silence` | number, 0.05 to 60 | no | `0.5` | Only remove pauses at least this long, in seconds |
| `padding` | number, 0 to 2 | no | `0.1` | Silence kept on each side of a cut, in seconds |
| `cut` | one of: pauses, ends | no | `pauses` | pauses cuts silent starts and ends and every pause of at least `min_silence`; ends cuts only the silence before the first sound and after the last |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `silence-remover`, `trim-silence`.

## reverse-audio

Reverse audio so it plays backwards

Play backwards:

```bash
kimoyo reverse-audio voice.wav -o out/reversed.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "reverse-audio",
  "arguments": {
    "input": "voice.wav",
    "output": "out/reversed.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `audio-reverser`.

## timeline-render

Render an edit plan of video, picture and sound clips laid out on a timeline into a video, still frames or the mixed sound

A two-second colour card:

```bash
kimoyo timeline-render --plan '{"version":1,"canvas":{"width":160,"height":90,"fps":{"num":25,"den":1},"frames":50,"background":"#203040"},"sources":[]}' -o out/card.mp4
```

Stills of chosen frames:

```bash
kimoyo timeline-render --plan '{"version":1,"canvas":{"width":160,"height":90,"fps":{"num":25,"den":1},"frames":50,"background":"#203040"},"sources":[]}' --mode frames --frames 0 49 -o out/stills
```

Only the mixed sound:

```bash
kimoyo timeline-render --plan '{"version":1,"canvas":{"width":160,"height":90,"fps":{"num":25,"den":1},"frames":50,"background":"#203040"},"sources":[]}' --mode audio -o out/mix.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "timeline-render",
  "arguments": {
    "plan": "{\"version\":1,\"canvas\":{\"width\":160,\"height\":90,\"fps\":{\"num\":25,\"den\":1},\"frames\":50,\"background\":\"#203040\"},\"sources\":[]}",
    "output": "out/card.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `plan` or `plan_file` | text, 1 to 16777216 characters | yes |  | Edit plan as JSON: {version: 1, canvas: {width, height, fps: {num, den}, frames, background, color (version 2): rec709\|display-p3}, sources: \[{id, path, kind: video\|image\|audio}\], clips: \[{source, start, end, in, speed, fit: fit\|fill\|stretch, rect: {x, y, width, height}, opacity, fade\_in, fade\_out, gain\_db, mute, crop (version 2): {x, y, width, height}, keyframes (version 2): \[{time, scale, x, y, rotation, ease: linear\|smooth}\], grade (version 2): {exposure, brightness, contrast, saturation, mode: native\|ffmpeg709, domain: srgb\|bt709\|bt709-to-srgb}, background (version 2): {fit: fill\|fit, blur}}\], audio: \[{source, start, in, duration, gain\_db, fade\_in, fade\_out, speed (version 2)}\], transitions (version 2): \[{at, kind: fade\|flash\|blur\|zoom, duration}\], zooms (version 2): \[{start, end, scale, focus: {x, y}, follow\_cursor}\], cursor (version 2): {tracks: \[{source, samples\_file}\], pointer, scale, smooth, highlight}, camera (version 2): {feeds: \[{source, follows, offset, rect, shrink\_on\_zoom: {center: {x, y}, width, margin}}\], layout: pip\|none, mask: {shape, radius}, mirror, shadow, fullscreen: \[{start, end, ease\_in, ease\_out, window}\]}, backdrop (version 2): {padding, radius, shadow, gradient, wallpaper, blur}, annotations (version 2): \[{start, end, position: {x, y}, size: {width, height}, text: {content, color, background, font\_size, highlight, words, style}, blur: {mode: gaussian\|mosaic, amount}, image: {source}, arrow: {color}}\]}. Clip start, end and fades are output frame numbers and later clips draw on top; audio start is an output frame number; `in`, `duration` and audio fades are seconds; sound at a speed other than 1 keeps its pitch (version 2) |
| `mode` | one of: video, frames, audio, gif | no | `video` | video writes the whole timeline as H.264 MP4, frames writes PNG pictures of chosen frames, audio writes only the mixed sound, gif writes an animated GIF the way Studio's GIF export does |
| `frames` | list of 1 to 10000 strings | no |  | Frame numbers to write as PNG pictures (mode frames) |
| `start_frame` | integer, 0 to 20736000 | no |  | First timeline frame to render (mode video or audio) |
| `end_frame` | integer, 1 to 20736000 | no |  | Timeline frame to stop before (mode video or audio) |
| `codec` | one of: h264, hevc, prores | no | `h264` | Video codec for mode video: h264 works everywhere; hevc (MP4 or MOV) and prores (MOV) are encoded by Apple's VideoToolbox and work only on macOS |
| `bit_depth` | one of: auto, 8, 10, 12 | no | `auto` | Bits per sample for mode video: auto writes ProRes at the depth of its format, 10 bits for the 422 profiles and 12 for 4444, and everything else at 8; 10 writes HEVC Main 10 or 10-bit ProRes and 12 writes ProRes 4444, which VideoToolbox encodes on macOS; 8 always writes 8 bits |
| `prores_profile` | one of: 422-proxy, 422-lt, 422, 422-hq, 4444 | no |  | ProRes flavour with `codec` prores (default 422-hq) |
| `quality` | one of: best, high, medium, low | no |  | Picture quality for h264 or hevc; higher keeps more detail and makes larger files. high when neither `quality` nor `video_bitrate` is given |
| `video_bitrate` | integer, 100 to 1000000 | no |  | Average video bitrate in kbps for h264 or hevc, instead of `quality`, with no peak limit; simple pictures use less |
| `keyframe_interval` | integer, 1 to 10000 | no |  | Most frames from one keyframe to the next for h264 or hevc; ten seconds of frames, at most 600, when not given |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `require_hardware` | boolean | no | `false` | Encode h264 or hevc on a hardware encoder whatever the `speed`, and stop with an error when this computer has none for that codec and size |
| `bitrate` | integer, 32 to 320 | no | `192` | AAC bitrate in kbps for the sound |
| `audio_codec` | one of: aac, pcm | no | `aac` | Sound in mode video: aac, or pcm for uncompressed 24-bit sound (MOV only) |
| `sample_rate` | one of: 44100, 48000, 96000 | no | `48000` | Sample rate of the sound in Hz |
| `channels` | one of: mono, stereo | no | `stereo` | Channels of the sound; mono keeps what is in every channel |
| `gif_fps` | integer, 1 to 120 | no | `15` | Pictures per second for mode gif; picture i shows the timeline at i / gif\_fps seconds |
| `max_width` | integer, 0 to 8192 | no | `0` | Shrink a wider canvas to this width for mode gif, keeping its shape; 0 keeps the canvas size |
| `play_once` | boolean | no | `false` | Mode gif plays once instead of looping forever |
| `output_color` | one of: canvas, rec709, display-p3 | no | `canvas` | Colour space of the picture for every mode but audio: canvas keeps the plan's `canvas.color`; rec709 and display-p3 convert the picture to that space and tag it accordingly whatever the plan says |
| `output_width` | integer, 16 to 8192 | no |  | Width in pixels to compose mode video at, even and at most the canvas width: layers, text and effects are drawn at this size rather than scaled afterwards. Without `output_height` the height keeps the canvas shape |
| `output_height` | integer, 16 to 8192 | no |  | Height in pixels to compose mode video at, even and at most the canvas height. Without `output_width` the width keeps the canvas shape |
| `output` | output path | no |  | Output video (.mp4 or .mov), sound (.wav, .aiff or .m4a), GIF (.gif) or, for frames, a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `render-timeline`, `edit-render`.

## tone-generator

Generate a sine, square, sawtooth or triangle tone at any frequency

Two seconds of A440:

```bash
kimoyo tone-generator --frequency 440 --duration 2 -o out/a440.wav
```

Stereo square wave as FLAC:

```bash
kimoyo tone-generator --frequency 1000 --waveform square --duration 1 --channels stereo -o out/square.flac
```

Over MCP (`run_tool`):

```json
{
  "name": "tone-generator",
  "arguments": {
    "frequency": 440,
    "duration": 2,
    "output": "out/a440.wav"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `frequency` | number, 1 to 96000 | no | `440` | Frequency in Hz; at most half the sample rate |
| `waveform` | one of: sine, square, sawtooth, triangle | no | `sine` | Wave shape |
| `duration` | number, 0.01 to 3600 | no | `5` | Length in seconds |
| `volume_db` | number, -60 to 0 | no | `-6` | Peak level in dBFS |
| `fade` | number, 0 to 10 | no | `0.01` | Fade-in and fade-out length in seconds, to avoid clicks |
| `channels` | one of: mono, stereo | no | `mono` | Channel layout |
| `rate` | integer, 8000 to 192000 | no | `44100` | Sample rate in Hz |
| `format` | one of: wav, flac, aiff, alac, mp3, aac, m4a, opus, ogg | no |  | Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `bitrate` | integer, 8 to 512 | no |  | Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `sine-wave-generator`, `square-wave-generator`, `sawtooth-wave-generator`, `triangle-wave-generator`, `test-tone`.

## video-add-audio

Put an audio file on a video, replacing its sound or mixed with it; the picture is copied

Replace the soundtrack:

```bash
kimoyo video-add-audio clip.mp4 --audio voice.wav -o out/scored.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-add-audio",
  "arguments": {
    "input": "clip.mp4",
    "audio": "voice.wav",
    "output": "out/scored.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `audio` | path to an existing file | yes |  | Audio file to add |
| `mode` | one of: replace, mix | no | `replace` | replace drops the video's own sound; mix plays both together |
| `audio_volume_db` | number, -60 to 30 | no | `0` | Gain for the added audio in dB |
| `video_volume_db` | number, -60 to 30 | no | `0` | Gain for the video's own sound in dB (mix mode) |
| `loop` | boolean | no | `false` | Repeat the added audio until the video ends |
| `fade_out` | number, 0 to 60 | no | `0` | Fade the added audio out over this many seconds at the end |
| `bitrate` | integer, 32 to 320 | no | `160` | AAC bitrate in kbps for the new audio |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `add-music-to-video`, `replace-video-audio`, `mix-audio-into-video`.

## video-adjust

Change a video's brightness, contrast, saturation and gamma, and re-encode it as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source, where everything up to SDR white changes as it would in SDR

Brighter and more vivid:

```bash
kimoyo video-adjust clip.mp4 --brightness 0.05 --contrast 1.1 --saturation 1.2 -o out/adjusted.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-adjust",
  "arguments": {
    "input": "clip.mp4",
    "brightness": 0.05,
    "contrast": 1.1,
    "saturation": 1.2,
    "output": "out/adjusted.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `brightness` | number, -1 to 1 | no | `0` | Added to the picture, from -1 (black) to 1 (white) |
| `contrast` | number, 0 to 4 | no | `1` | Contrast around mid gray; 1 keeps it |
| `saturation` | number, 0 to 3 | no | `1` | Color intensity; 0 is gray, 1 keeps it |
| `gamma` | number, 0.1 to 10 | no | `1` | Gamma; above 1 brightens the shadows |
| `codec` | one of: auto, h264, hevc | no | `auto` | Video codec: auto keeps an HDR (PQ or HLG) source as HEVC Main 10 through VideoToolbox on macOS and writes H.264 at 8 bits for everything else; h264 always writes H.264, with an HDR picture tone-mapped to SDR (BT.709); hevc works only on macOS |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `output` | output path | no |  | Output video (.mp4 or .mov), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `adjust-video-colors`, `video-color-correction`, `video-grayscale`.

## video-compress

Shrink a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) by re-encoding it as H.264, or HEVC on macOS, at a lower quality or bitrate, optionally at a smaller size

Smaller at medium quality:

```bash
kimoyo video-compress clip.mp4 -o out/smaller.mp4
```

Fixed bitrate:

```bash
kimoyo video-compress clip.mp4 --quality low --bitrate 200 -o out/200k.mp4
```

Aim for a file size:

```bash
kimoyo video-compress clip.mp4 --target-size 0.05 -o out/50kb.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-compress",
  "arguments": {
    "input": "clip.mp4",
    "output": "out/smaller.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `codec` | one of: h264, hevc | no | `h264` | Video codec: h264 works everywhere; hevc makes smaller files and is encoded by Apple's VideoToolbox, so it works only on macOS |
| `quality` | one of: best, high, medium, low | no | `medium` | Picture quality: best, high, medium or low. Each level keeps a constant look and spends fewer bits on simple or static footage, such as screen recordings |
| `bitrate` | integer, 100 to 100000 | no |  | Target video bitrate in kbit/s, instead of a quality level. A very low rate, around 100 at 720p, can be exceeded, and a still picture can turn much coarser once it starts to scroll; when the video comes out more than 10% above it, the result says so in `warnings` |
| `target_size` | number, 0.01 to 1000000 | no |  | Aim for a whole file of about this many megabytes (1 MB = 1,000,000 bytes), sound included, instead of a quality level or `bitrate` |
| `max_resolution` | one of: original, 2160, 1440, 1080, 720, 480, 360 | no | `original` | Scale down so the shorter side is at most this many pixels |
| `bit_depth` | one of: auto, 8, 10 | no | `auto` | Bits per sample of the encoded video: auto keeps a 10-bit or HDR source (PQ, HLG or BT.2020) at 10 bits with `codec` hevc (Main 10) or prores and writes 8 bits otherwise; 10 needs hevc or prores, which VideoToolbox encodes on macOS; 8 always writes 8 bits. An HDR (PQ or HLG) source written at 8 bits is tone-mapped to SDR (BT.709), noted in the result |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `output` | output path | no |  | Output video (.mp4 or .mov), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `compress-video`, `video-compressor`, `reduce-video-size`, `mp4-compressor`, `compress-video-hevc`.

## video-concat

Join videos end to end into MP4 or MOV: losslessly when every file shares the same codecs and encoding settings, or re-encoded to H.264 (HEVC Main 10 when a clip is 10-bit or HDR) and AAC so any clips fit together

Join two clips:

```bash
kimoyo video-concat clip.mov clip.mov -o out/joined.mov
```

Re-encode clips into one:

```bash
kimoyo video-concat clip.mp4 clip.mp4 --mode reencode -o out/merged.mp4
```

Re-encode clips into one 1280x720 video:

```bash
kimoyo video-concat clip.mp4 clip.mp4 --mode reencode --width 1280 --height 720 -o out/merged-720p.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-concat",
  "arguments": {
    "input": [
      "clip.mov",
      "clip.mov"
    ],
    "output": "out/joined.mov"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 2 to 100 paths to existing files | yes |  | Videos to join, in order |
| `mode` | one of: copy, reencode | no | `copy` | copy joins without re-encoding and needs identical encoding settings; reencode scales and pads every clip upright to the first clip's size (rounded down to even), keeping its shape, and cuts or pads each clip's sound with silence to the length of its picture |
| `width` | integer, 16 to 8192 | no |  | Frame width of the re-encoded video in pixels, rounded down to even; set it with `height` (default: the first clip's width) |
| `height` | integer, 16 to 8192 | no |  | Frame height of the re-encoded video in pixels, rounded down to even; set it with `width` (default: the first clip's height) |
| `codec` | one of: auto, h264, hevc, prores | no | `auto` | Video codec of the re-encoded video: auto writes HEVC Main 10 through VideoToolbox on macOS for a 10-bit or HDR source (PQ, HLG or BT.2020) or with `bit_depth` 10, and H.264 otherwise (on other systems the video is H.264); every 8-bit output of a PQ or HLG source is tone-mapped to SDR (BT.709), noted in the result; hevc (MP4 or MOV) and prores (MOV) are encoded by Apple's VideoToolbox and work only on macOS |
| `prores_profile` | one of: 422-proxy, 422-lt, 422, 422-hq, 4444 | no |  | ProRes flavour with `codec` prores (default 422-hq) |
| `bit_depth` | one of: auto, 8, 10 | no | `auto` | Bits per sample of the encoded video: auto keeps a 10-bit or HDR source (PQ, HLG or BT.2020) at 10 bits with `codec` hevc (Main 10) or prores and writes 8 bits otherwise; 10 needs hevc or prores, which VideoToolbox encodes on macOS; 8 always writes 8 bits. An HDR (PQ or HLG) source written at 8 bits is tone-mapped to SDR (BT.709), noted in the result |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `video-joiner`, `merge-videos`, `mp4-joiner`.

## video-converter

Convert a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV) to H.264 MP4 or MOV (copying the audio losslessly, or re-encoding it to AAC when an MP4 cannot hold it), HEVC MP4 or MOV and ProRes MOV on macOS, AV1 WebM with Opus sound, H.264 or AV1 MKV, AVI with MP3 sound (H.264 without reordered frames at a constant rate, or the original stream when it is already MPEG-4 Part 2 or Motion JPEG; very old players may not open H.264 in AVI), or an animated GIF or WebP

Re-encode to MP4:

```bash
kimoyo video-converter clip.mp4 -o out/converted.mp4
```

To QuickTime MOV:

```bash
kimoyo video-converter clip.mp4 --format mov --speed fast -o out/converted.mov
```

To AV1 WebM:

```bash
kimoyo video-converter clip.mp4 --format webm --speed fast -o out/clip.webm
```

To animated WebP:

```bash
kimoyo video-converter clip.mp4 --format webp --width 96 --fps 5 -o out/clip.webp
```

Keep HEVC as HEVC:

```bash
kimoyo video-converter clip-hevc.mp4 --format mp4 -o out/kept.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-converter",
  "arguments": {
    "input": "clip.mp4",
    "output": "out/converted.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `format` | one of: mp4, mov, webm, mkv, avi, gif, webp | no |  | Output format (default: from the output name, else mp4, or mov for ProRes) |
| `codec` | one of: auto, h264, av1, hevc, prores | no | `auto` | Video codec: auto picks AV1 for WebM; for MP4 and MOV it keeps an HEVC source as HEVC, copying the stream when it can and otherwise re-encoding it through VideoToolbox on macOS (H.264 elsewhere, noted in the result), re-encodes any other HDR (PQ or HLG) source as HEVC Main 10 on macOS, and picks H.264 for everything else; av1 also works for MKV; hevc (MP4 or MOV) and prores (MOV) are encoded by Apple's VideoToolbox and work only on macOS |
| `prores_profile` | one of: 422-proxy, 422-lt, 422, 422-hq, 4444 | no |  | ProRes flavour with `codec` prores (default 422-hq) |
| `bit_depth` | one of: auto, 8, 10 | no | `auto` | Bits per sample of the encoded video: auto keeps a 10-bit or HDR source (PQ, HLG or BT.2020) at 10 bits with `codec` hevc (Main 10) or prores and writes 8 bits otherwise; 10 needs hevc or prores, which VideoToolbox encodes on macOS; 8 always writes 8 bits. An HDR (PQ or HLG) source written at 8 bits is tone-mapped to SDR (BT.709), noted in the result |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `width` | integer, 16 to 3840 | no | `480` | Width of GIF or WebP output in pixels |
| `fps` | number, 1 to 30 | no | `10` | Frame rate of GIF or WebP output |
| `output` | output path | no |  | Output file (.mp4, .mov, .webm, .mkv, .avi, .gif or .webp), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `mov-to-mp4`, `mp4-to-mov`, `video-to-webp`, `convert-video`, `video-to-mp4`, `video-to-webm`, `mp4-to-webm`, `video-to-mkv`, `mp4-to-mkv`, `video-to-av1`, `video-to-hevc`, `video-to-prores`.

## video-crop

Crop a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) to a rectangle or an aspect ratio (1:1, 9:16, 4:5, 16:9) and re-encode it as H.264 MP4, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source

Square crop from the center:

```bash
kimoyo video-crop clip.mp4 --aspect 1:1 -o out/square.mp4
```

Exact rectangle:

```bash
kimoyo video-crop clip.mp4 --x 16 --y 8 --width 96 --height 64 --speed fast -o out/box.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-crop",
  "arguments": {
    "input": "clip.mp4",
    "aspect": "1:1",
    "output": "out/square.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `aspect` | one of: 1:1, 9:16, 4:5, 16:9, 4:3, 3:4 | no |  | Crop to this aspect ratio, keeping as much of the picture as possible |
| `position` | one of: center, top, bottom, left, right | no | `center` | Which part to keep when cropping to an aspect ratio |
| `x` | integer, 0 to 8192 | no |  | Left edge of the crop rectangle in pixels (default: centered) |
| `y` | integer, 0 to 8192 | no |  | Top edge of the crop rectangle in pixels (default: centered) |
| `width` | integer, 2 to 8192 | no |  | Width of the crop rectangle in pixels |
| `height` | integer, 2 to 8192 | no |  | Height of the crop rectangle in pixels |
| `codec` | one of: auto, h264, hevc | no | `auto` | Video codec: auto keeps an HDR (PQ or HLG) source as HEVC Main 10 through VideoToolbox on macOS and writes H.264 at 8 bits for everything else; h264 always writes H.264, with an HDR picture tone-mapped to SDR (BT.709); hevc works only on macOS |
| `remove_bars` | boolean | no | `false` | Find the black bars (letterbox or pillarbox) in frames sampled across the video and crop them away, instead of `aspect` or a rectangle |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `output` | output path | no |  | Output video (.mp4 or .mov), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `crop-video`, `video-to-square`, `video-to-vertical`.

## video-denoise

Clean up grain and sensor noise in a video with a spatial and temporal denoiser that keeps edges, and re-encode it as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source

Moderate cleanup:

```bash
kimoyo video-denoise clip.mp4 -o out/clean.mp4
```

Strong cleanup for low light:

```bash
kimoyo video-denoise clip.mp4 --luma-spatial 8 --chroma-spatial 6 --luma-temporal 12 --chroma-temporal 9 -o out/clean-strong.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-denoise",
  "arguments": {
    "input": "clip.mp4",
    "output": "out/clean.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `luma_spatial` | number, 0 to 100 | no | `4` | Spatial smoothing of brightness; 4 is moderate, 8 is strong |
| `chroma_spatial` | number, 0 to 100 | no |  | Spatial smoothing of color; defaults to three quarters of `luma_spatial` |
| `luma_temporal` | number, 0 to 100 | no |  | Smoothing of brightness across frames; defaults to 1.5 times `luma_spatial` |
| `chroma_temporal` | number, 0 to 100 | no |  | Smoothing of color across frames; defaults to `luma_temporal` scaled like the color |
| `codec` | one of: auto, h264, hevc | no | `auto` | Video codec: auto keeps an HDR (PQ or HLG) source as HEVC Main 10 through VideoToolbox on macOS and writes H.264 at 8 bits for everything else; h264 always writes H.264, with an HDR picture tone-mapped to SDR (BT.709); hevc works only on macOS |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `output` | output path | no |  | Output video (.mp4 or .mov), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `reduce-video-noise`, `denoise-video`, `remove-video-grain`.

## video-fade

Fade a video's picture in from black and out to black, fade its sound in and out at the sound's own ends, and re-encode it as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source

Fade in and out:

```bash
kimoyo video-fade clip.mp4 --fade-in 0.5 --fade-out 0.5 -o out/faded.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-fade",
  "arguments": {
    "input": "clip.mp4",
    "fade_in": 0.5,
    "fade_out": 0.5,
    "output": "out/faded.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `fade_in` | number, 0 to 3600 | no | `1` | Seconds of fade in from black at the start |
| `fade_out` | number, 0 to 3600 | no | `1` | Seconds of fade out to black at the end |
| `codec` | one of: auto, h264, hevc | no | `auto` | Video codec: auto keeps an HDR (PQ or HLG) source as HEVC Main 10 through VideoToolbox on macOS and writes H.264 at 8 bits for everything else; h264 always writes H.264, with an HDR picture tone-mapped to SDR (BT.709); hevc works only on macOS |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `output` | output path | no |  | Output video (.mp4 or .mov), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `fade-video`, `video-fade-in-out`.

## video-fps

Change a video's frame rate by repeating or dropping frames, keeping its length and sound; the video is re-encoded as H.264, with an HDR (PQ or HLG) picture tone-mapped to SDR (BT.709)

Bring a clip to 12 fps:

```bash
kimoyo video-fps clip.mp4 --fps 12 -o out/12fps.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-fps",
  "arguments": {
    "input": "clip.mp4",
    "fps": 12,
    "output": "out/12fps.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `fps` | number, 1 to 120 | yes |  | New frame rate |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `change-frame-rate`, `video-frame-rate`.

## video-frames

Save frames of a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) as PNG, JPEG, WebP, QOI, PNM or farbfeld images: every N seconds, at given times, or every Nth frame

One frame per second:

```bash
kimoyo video-frames clip.mp4 -o out/frames
```

Frames at given times as JPEG:

```bash
kimoyo video-frames clip.mp4 --at 0.5 0:01.5 --format jpg -o out/stills
```

Every 16th frame, 96 pixels wide:

```bash
kimoyo video-frames clip.mp4 --every-frame 16 --width 96 -o out/small
```

One raw QOI frame for a decoder-free preview:

```bash
kimoyo video-frames clip.mp4 --at 1 -o out/frame.qoi
```

Over MCP (`run_tool`):

```json
{
  "name": "video-frames",
  "arguments": {
    "input": "clip.mp4",
    "output": "out/frames"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `every` | number, 0.04 to 3600 | no |  | Save one frame every this many seconds (the default is every second) |
| `at` | list of 1 to 1000 strings | no |  | Times to capture, in seconds or as m:ss or h:mm:ss, for example 1.5 or 0:12 |
| `every_frame` | integer, 1 to 100000 | no |  | Save every Nth frame instead; 1 saves every frame |
| `start` | number, 0 to 86400 | no | `0` | Start time in seconds |
| `end` | number, 0.001 to 86400 | no |  | End time in seconds; defaults to the end |
| `format` | one of: png, jpg, webp, qoi, pnm, farbfeld | no |  | Image format (default: from the output name, else png); qoi, pnm (binary P6) and farbfeld are simple pixel formats that need no image decoder |
| `width` | integer, 16 to 7680 | no |  | Scale frames to this width; the height keeps the aspect ratio |
| `quality` | integer, 1 to 100 | no | `90` | JPEG quality |
| `max_frames` | integer, 1 to 10000 | no | `1000` | Refuse to write more frames than this |
| `output` | output path | no |  | Output folder, or an image file when one frame is captured |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `extract-frames`, `video-to-images`, `video-to-jpg`, `video-to-png`, `video-screenshot`.

## video-inspector

Show a video's (MP4, MOV, MKV, WebM, AVI, MPEG-TS, MPEG-PS) duration, tracks, codecs, resolution, frame rate (also as a fraction), bitrate, rotation, creation time, pixel format, bit depth, chroma subsampling, colour primaries, transfer, matrix, range, HDR and its mastering display and light levels; audio-only files are read from their headers without decoding

Inspect a MOV file:

```bash
kimoyo video-inspector clip.mov
```

Inspect an audio-only file:

```bash
kimoyo video-inspector voice.wav
```

Over MCP (`run_tool`):

```json
{
  "name": "video-inspector",
  "arguments": {
    "input": "clip.mov"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video or audio file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or DV video, or an audio-only file such as MP3, WAV, FLAC, AIFF, M4A (AAC or ALAC), Opus, Ogg Vorbis, WavPack, APE, TTA, AC-3, DTS, AMR, CAF or MKA |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `video-info`, `video-metadata`, `mp4-inspector`.

## video-loop

Repeat a video several times end to end, losslessly into MP4 or MOV

Play a clip three times:

```bash
kimoyo video-loop clip.mov --count 3 -o out/loop.mov
```

Over MCP (`run_tool`):

```json
{
  "name": "video-loop",
  "arguments": {
    "input": "clip.mov",
    "count": 3,
    "output": "out/loop.mov"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `count` | integer, 2 to 100 | no | `2` | How many times the video plays in total |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `loop-video`, `repeat-video`.

## video-mux

Put one file's picture and another file's sound together without re-encoding either: every packet, its timing, the encoder delay and the end padding are copied as they are

Give a video another file's soundtrack:

```bash
kimoyo video-mux clip.mp4 --audio clip.mov -o out/muxed.mov
```

Over MCP (`run_tool`):

```json
{
  "name": "video-mux",
  "arguments": {
    "input": "clip.mp4",
    "audio": "clip.mov",
    "output": "out/muxed.mov"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `audio` | path to an existing file | yes |  | File whose first sound track is copied |
| `timescale` | integer, 1 to 10000000 | no |  | Movie timescale in ticks per second; defaults to 1000, like FFmpeg |
| `output` | output path | no |  | Output video (.mp4, .mov or .m4v), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `mux-video-audio`, `copy-audio-into-video`.

## video-remux

Rewrap a video into MP4 or MOV without re-encoding: H.264 or HEVC from MPEG-TS (.ts, .m2ts, .mts), MKV, WebM or another MP4/MOV, with its audio copied

Rewrap a MOV into MP4:

```bash
kimoyo video-remux clip.mov -o out/rewrapped.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-remux",
  "arguments": {
    "input": "clip.mov",
    "output": "out/rewrapped.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `ts-to-mp4`, `m2ts-to-mp4`, `mkv-to-mp4`, `change-video-container`.

## video-repair

Repair an MP4 or MOV recording that will not open because it was cut off by a crash, a full disk or a dropped connection: copies every complete frame into a new MP4 or MOV, rebuilding a missing index from the H.264 or HEVC video and AAC sound, without re-encoding

Repair a recording that was cut off:

```bash
kimoyo video-repair cut-off.mp4 -o out/repaired.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-repair",
  "arguments": {
    "input": "cut-off.mp4",
    "output": "out/repaired.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | The damaged MP4 or MOV recording; it is only read, never changed |
| `reference` | path to an existing file | no |  | A good recording made with the same app, camera and settings; its codec settings are used when the damaged file has lost them with its index |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `repair-mp4`, `recover-video`, `fix-corrupted-video`, `rebuild-moov`.

## video-resize

Scale a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) to a new width, height or percentage and re-encode it as H.264 MP4, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source

Half size:

```bash
kimoyo video-resize clip.mp4 --scale 50 -o out/half.mp4
```

Fit inside 128x128:

```bash
kimoyo video-resize clip.mp4 --width 128 --height 128 -o out/fit.mp4
```

Square with black bars:

```bash
kimoyo video-resize clip.mp4 --aspect 1:1 --fit pad -o out/square.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-resize",
  "arguments": {
    "input": "clip.mp4",
    "scale": 50,
    "output": "out/half.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `width` | integer, 16 to 7680 | no |  | Target width in pixels |
| `height` | integer, 16 to 7680 | no |  | Target height in pixels |
| `scale` | number, 1 to 400 | no |  | Scale by this percentage instead |
| `aspect` | one of: 1:1, 9:16, 4:5, 16:9, 4:3, 3:4 | no |  | Exact shape for social posts; the other side follows the source or `width`/`height` |
| `fit` | one of: contain, pad, blur, cover, stretch | no | `contain` | With both width and height or an aspect: contain fits inside, pad fits inside on black bars at the exact size, blur fits inside on a blurred, dimmed copy of the picture, cover fills and crops, stretch ignores the aspect ratio |
| `codec` | one of: auto, h264, hevc | no | `auto` | Video codec: auto keeps an HDR (PQ or HLG) source as HEVC Main 10 through VideoToolbox on macOS and writes H.264 at 8 bits for everything else; h264 always writes H.264, with an HDR picture tone-mapped to SDR (BT.709); hevc works only on macOS |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `output` | output path | no |  | Output video (.mp4 or .mov), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `resize-video`, `video-scaler`, `video-to-720p`, `resize-for-social`.

## video-reverse

Play a video backwards, re-encoded to H.264 MP4, with its sound reversed too; an HDR (PQ or HLG) picture is tone-mapped to SDR (BT.709)

Play a clip backwards:

```bash
kimoyo video-reverse clip.mp4 -o out/backwards.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-reverse",
  "arguments": {
    "input": "clip.mp4",
    "output": "out/backwards.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `audio` | one of: reverse, drop | no | `reverse` | reverse plays the sound backwards as well; drop removes it |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `bitrate` | integer, 32 to 320 | no | `160` | AAC bitrate in kbps for re-encoded audio |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `reverse-video`, `rewind-video`.

## video-rotate

Rotate or mirror a video (MP4 or MOV output): losslessly by setting its display matrix, or by turning the pixels themselves and re-encoding as H.264, or as HEVC Main 10 for a 10-bit or HDR source

Rotate 90 degrees clockwise:

```bash
kimoyo video-rotate clip.mov --rotate 90 -o out/rotated.mov
```

Mirror horizontally:

```bash
kimoyo video-rotate clip.mov --rotate 0 --flip horizontal -o out/mirrored.mov
```

Turn the pixels a quarter turn:

```bash
kimoyo video-rotate clip.mp4 --rotate 90 --mode pixels -o out/turned.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-rotate",
  "arguments": {
    "input": "clip.mov",
    "rotate": "90",
    "output": "out/rotated.mov"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `rotate` | one of: 0, 90, 180, 270 | no | `90` | Clockwise rotation in degrees |
| `flip` | one of: none, horizontal, vertical | no | `none` | Mirror the picture |
| `absolute` | boolean | no | `false` | Replace the current orientation instead of adding to it |
| `mode` | one of: metadata, pixels | no | `metadata` | metadata sets the display matrix without re-encoding; pixels turns the picture itself, applying any rotation the file already has, and re-encodes it with even dimensions and rotation 0 |
| `codec` | one of: auto, h264, hevc, prores | no | `auto` | Video codec of the re-encoded video: auto writes HEVC Main 10 through VideoToolbox on macOS for a 10-bit or HDR source (PQ, HLG or BT.2020) or with `bit_depth` 10, and H.264 otherwise (on other systems the video is H.264); every 8-bit output of a PQ or HLG source is tone-mapped to SDR (BT.709), noted in the result; hevc (MP4 or MOV) and prores (MOV) are encoded by Apple's VideoToolbox and work only on macOS |
| `prores_profile` | one of: 422-proxy, 422-lt, 422, 422-hq, 4444 | no |  | ProRes flavour with `codec` prores (default 422-hq) |
| `bit_depth` | one of: auto, 8, 10 | no | `auto` | Bits per sample of the encoded video: auto keeps a 10-bit or HDR source (PQ, HLG or BT.2020) at 10 bits with `codec` hevc (Main 10) or prores and writes 8 bits otherwise; 10 needs hevc or prores, which VideoToolbox encodes on macOS; 8 always writes 8 bits. An HDR (PQ or HLG) source written at 8 bits is tone-mapped to SDR (BT.709), noted in the result |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `rotate-video`, `flip-video`, `mirror-video`.

## video-speed

Speed up or slow down a video (MP4 or MOV output) by rescaling its timestamps, re-encoding only when the frame rate would pass `max_fps` or `upright` is set; the audio is time-stretched with its pitch kept

Twice as fast without sound:

```bash
kimoyo video-speed clip.mov --speed 2 --audio drop -o out/fast.mov
```

Half speed, pitch kept:

```bash
kimoyo video-speed clip.mov --speed 0.5 -o out/slow.mov
```

Four times as fast at 60 fps at most:

```bash
kimoyo video-speed clip.mp4 --speed 4 --audio drop -o out/quick.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-speed",
  "arguments": {
    "input": "clip.mov",
    "speed": 2,
    "audio": "drop",
    "output": "out/fast.mov"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `speed` | number, 0.25 to 4 | yes |  | Speed factor; 2 is twice as fast |
| `audio` | one of: keep, drop | no | `keep` | keep time-stretches the soundtrack (pitch kept) into 16-bit PCM in a .mov file; drop removes it |
| `max_fps` | number, 1 to 240 | no | `60` | Highest output frame rate; a speed-up that would pass it re-encodes the video at this rate, keeping evenly spaced frames |
| `upright` | boolean | no | `false` | Re-encode the video (H.264, or HEVC Main 10 for a 10-bit or HDR source; see `codec`) with any rotation or mirroring applied to the pixels and the size rounded down to even numbers, so it plays upright with rotation 0 |
| `codec` | one of: auto, h264, hevc, prores | no | `auto` | Video codec of the re-encoded video: auto writes HEVC Main 10 through VideoToolbox on macOS for a 10-bit or HDR source (PQ, HLG or BT.2020) or with `bit_depth` 10, and H.264 otherwise (on other systems the video is H.264); every 8-bit output of a PQ or HLG source is tone-mapped to SDR (BT.709), noted in the result; hevc (MP4 or MOV) and prores (MOV) are encoded by Apple's VideoToolbox and work only on macOS |
| `prores_profile` | one of: 422-proxy, 422-lt, 422, 422-hq, 4444 | no |  | ProRes flavour with `codec` prores (default 422-hq) |
| `bit_depth` | one of: auto, 8, 10 | no | `auto` | Bits per sample of the encoded video: auto keeps a 10-bit or HDR source (PQ, HLG or BT.2020) at 10 bits with `codec` hevc (Main 10) or prores and writes 8 bits otherwise; 10 needs hevc or prores, which VideoToolbox encodes on macOS; 8 always writes 8 bits. An HDR (PQ or HLG) source written at 8 bits is tone-mapped to SDR (BT.709), noted in the result |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `change-video-speed`, `speed-up-video`, `slow-motion-video`.

## video-split

Split a video into parts of a fixed length or a set number of parts, losslessly into MP4 or MOV

Cut into one-second parts:

```bash
kimoyo video-split clip.mov --segment 1 -o out/parts
```

Cut into two equal parts:

```bash
kimoyo video-split clip.mov --mode parts --parts 2 -o out/halves
```

Over MCP (`run_tool`):

```json
{
  "name": "video-split",
  "arguments": {
    "input": "clip.mov",
    "segment": 1,
    "output": "out/parts"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `mode` | one of: time, parts, at | no | `time` | time cuts every `segment` seconds; parts cuts into `parts` equal pieces; at cuts at each of `times` |
| `segment` | number, 0.1 to 86400 | no | `60` | Length of each part in seconds (time mode) |
| `parts` | integer, 2 to 1000 | no | `2` | Number of equal parts (parts mode) |
| `times` | list of 1 to 10000 strings | no |  | Times to cut at, in seconds or m:ss (at mode) |
| `boundaries` | one of: keyframe, exact | no | `keyframe` | keyframe starts every part on a keyframe so parts share no frames; exact cuts at the exact times and hides the frames before each start |
| `output` | output path | no |  | Folder for the parts (default: a new folder beside the input) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `split-video`, `video-splitter`.

## video-stabilize

Smooth out shaky handheld video: measures the camera's motion, smooths its path and moves each frame back onto it, like FFmpeg's deshake and vidstab; the video is re-encoded as H.264, with an HDR (PQ or HLG) picture tone-mapped to SDR (BT.709)

Steady a handheld clip:

```bash
kimoyo video-stabilize clip.mp4 --speed fast -o out/steady.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-stabilize",
  "arguments": {
    "input": "clip.mp4",
    "speed": "fast",
    "output": "out/steady.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `strength` | one of: normal, strong | no | `normal` | normal smooths the camera path over about a second; strong over about two and allows bigger corrections |
| `range` | integer, 4 to 512 | no |  | Largest correction in pixels; defaults to 32, or 64 when strong |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `output` | output path | no |  | Output video (.mp4 or .mov), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `deshake`, `stabilize-video`.

## video-subtitles

Burn SRT or WebVTT captions into a video's picture, or add them as a soft mov\_text subtitle track; burned video is H.264, or HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source, with white at SDR white

Burn captions:

```bash
kimoyo video-subtitles clip.mp4 --subtitles captions.srt -o out/captioned.mp4
```

Add a subtitle track:

```bash
kimoyo video-subtitles clip.mp4 --subtitles captions.srt --mode track -o out/subtitled.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-subtitles",
  "arguments": {
    "input": "clip.mp4",
    "subtitles": "captions.srt",
    "output": "out/captioned.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `subtitles` | path to an existing file | yes |  | SRT or WebVTT captions file |
| `mode` | one of: burn, track | no | `burn` | burn draws the captions into the picture; track adds a subtitle track players can switch on |
| `size` | number, 1 to 20 | no | `5.5` | Burned text height as a percentage of the video height |
| `color` | text, 1 to 2000 characters | no | `#FFFFFF` | Burned text color |
| `box` | boolean | no | `false` | Draw a dark box behind burned captions |
| `position` | one of: bottom, top | no | `bottom` | Where burned captions sit |
| `codec` | one of: auto, h264, hevc | no | `auto` | Video codec: auto keeps an HDR (PQ or HLG) source as HEVC Main 10 through VideoToolbox on macOS and writes H.264 at 8 bits for everything else; h264 always writes H.264, with an HDR picture tone-mapped to SDR (BT.709); hevc works only on macOS |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `output` | output path | no |  | Output video (.mp4 or .mov), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `burn-subtitles`, `add-subtitle-track`.

## video-thumbnails

Make a contact sheet: a grid of evenly spaced frames from a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE), with their times

Four by four sheet:

```bash
kimoyo video-thumbnails clip.mp4 -o out/sheet.jpg
```

Three in a row as PNG without times:

```bash
kimoyo video-thumbnails clip.mp4 --columns 3 --rows 1 --tile-width 96 --times hide -o out/strip.png
```

Over MCP (`run_tool`):

```json
{
  "name": "video-thumbnails",
  "arguments": {
    "input": "clip.mp4",
    "output": "out/sheet.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `columns` | integer, 1 to 12 | no | `4` | Thumbnails per row |
| `rows` | integer, 1 to 12 | no | `4` | Rows of thumbnails |
| `tile_width` | integer, 32 to 1920 | no | `320` | Width of each thumbnail in pixels |
| `gap` | integer, 0 to 64 | no | `6` | Space between thumbnails in pixels |
| `background` | text, 1 to 32 characters | no | `#111111` | Background color, as a name or hex code |
| `times` | one of: show, hide | no | `show` | Print each thumbnail's time in its corner |
| `format` | one of: png, jpg, webp, qoi, pnm, farbfeld | no |  | Image format (default: from the output name, else jpg); qoi, pnm (binary P6) and farbfeld are simple pixel formats that need no image decoder |
| `quality` | integer, 1 to 100 | no | `90` | JPEG quality |
| `output` | output path | no |  | Output image (.png, .jpg, .webp, .qoi, .ppm or .ff), or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `video-contact-sheet`, `video-thumbnail`, `video-storyboard`.

## video-to-gif

Turn a clip of a video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) into an animated GIF with an optimized palette, dithering and frame differencing

Whole clip as a GIF:

```bash
kimoyo video-to-gif clip.mp4 --width 128 -o out/clip.gif
```

One second at 8 fps, 64 colors:

```bash
kimoyo video-to-gif clip.mp4 --start 0.5 --duration 1 --fps 8 --width 96 --colors 64 -o out/short.gif
```

Over MCP (`run_tool`):

```json
{
  "name": "video-to-gif",
  "arguments": {
    "input": "clip.mp4",
    "width": 128,
    "output": "out/clip.gif"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video (H.264, HEVC, AV1, VP8, VP9, MPEG-1/2, MPEG-4 Part 2, ProRes, Motion JPEG, DV, DVCPRO HD, uncompressed 4:2:2, FFV1, H.263, Theora, Apple Animation, PNG, Ut Video, Cinepak, Microsoft Video 1 or Microsoft RLE) in MP4, MOV, M4V, 3GP, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or raw DV |
| `start` | number, 0 to 86400 | no | `0` | Start time in seconds |
| `end` | number, 0.001 to 86400 | no |  | End time in seconds; defaults to the end |
| `duration` | number, 0.04 to 86400 | no |  | Length in seconds, instead of `end` |
| `fps` | number, 1 to 30 | no | `12` | Frames per second of the GIF |
| `width` | integer, 16 to 3840 | no | `480` | Width in pixels; the height keeps the aspect ratio (never larger than the video) |
| `colors` | integer, 2 to 256 | no | `256` | Palette size |
| `dither` | one of: floyd-steinberg, none | no | `floyd-steinberg` | Dithering: floyd-steinberg is smoother, none is smaller and crisper |
| `speed` | number, 0.25 to 4 | no | `1` | Playback speed; 2 plays twice as fast |
| `loops` | integer, 0 to 1000 | no | `0` | How many times to play; 0 loops forever |
| `output` | output path | no |  | Output .gif file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `mp4-to-gif`, `mov-to-gif`, `gif-from-video`.

## video-trim

Cut a clip out of a video (MP4, MOV, MKV, WebM, AVI) into MP4 or MOV, losslessly without re-encoding, or re-encoded upright with even dimensions

Cut from 1.5 s to 2.5 s:

```bash
kimoyo video-trim clip.mov --start 1.5 --end 2.5 -o out/cut.mov
```

Start on the previous keyframe:

```bash
kimoyo video-trim clip.mov --start 1.5 --duration 1 --start-mode keyframe -o out/keyframe.mov
```

Cut upright with even dimensions:

```bash
kimoyo video-trim clip.mp4 --start 0.4 --end 1.4 --upright -o out/upright.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-trim",
  "arguments": {
    "input": "clip.mov",
    "start": 1.5,
    "end": 2.5,
    "output": "out/cut.mov"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `start` | number, 0 to 86400 | no | `0` | Start time in seconds |
| `end` | number, 0.001 to 86400 | no |  | End time in seconds; defaults to the end |
| `duration` | number, 0.001 to 86400 | no |  | Length to keep in seconds, instead of `end` |
| `start_mode` | one of: exact, keyframe | no | `exact` | exact starts at `start` using an edit list (frames back to the previous keyframe are stored but hidden, and the result reports them); keyframe moves the start back to that keyframe |
| `upright` | boolean | no | `false` | Re-encode the video (H.264, or HEVC Main 10 for a 10-bit or HDR source; see `codec`) with any rotation or mirroring applied to the pixels and the size rounded down to even numbers, so it plays upright with rotation 0 |
| `codec` | one of: auto, h264, hevc, prores | no | `auto` | Video codec of the re-encoded video: auto writes HEVC Main 10 through VideoToolbox on macOS for a 10-bit or HDR source (PQ, HLG or BT.2020) or with `bit_depth` 10, and H.264 otherwise (on other systems the video is H.264); every 8-bit output of a PQ or HLG source is tone-mapped to SDR (BT.709), noted in the result; hevc (MP4 or MOV) and prores (MOV) are encoded by Apple's VideoToolbox and work only on macOS |
| `prores_profile` | one of: 422-proxy, 422-lt, 422, 422-hq, 4444 | no |  | ProRes flavour with `codec` prores (default 422-hq) |
| `bit_depth` | one of: auto, 8, 10 | no | `auto` | Bits per sample of the encoded video: auto keeps a 10-bit or HDR source (PQ, HLG or BT.2020) at 10 bits with `codec` hevc (Main 10) or prores and writes 8 bits otherwise; 10 needs hevc or prores, which VideoToolbox encodes on macOS; 8 always writes 8 bits. An HDR (PQ or HLG) source written at 8 bits is tone-mapped to SDR (BT.709), noted in the result |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `trim-video`, `video-cutter`, `mp4-cutter`.

## video-volume

Make a video's sound louder or quieter; the picture is copied and the audio re-encoded to AAC

Turn the sound down:

```bash
kimoyo video-volume clip.mov --volume-db -6 -o out/quiet.mov
```

Over MCP (`run_tool`):

```json
{
  "name": "video-volume",
  "arguments": {
    "input": "clip.mov",
    "volume_db": -6,
    "output": "out/quiet.mov"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `mode` | one of: adjust, normalize | no | `adjust` | adjust changes the sound by `volume_db`; normalize evens it out to `target_lufs` |
| `volume_db` | number, -60 to 30 | no | `0` | Gain in dB; negative is quieter, positive is louder (adjust mode) |
| `target_lufs` | number, -40 to -5 | no | `-16` | Loudness to reach in LUFS (normalize mode) |
| `bitrate` | integer, 32 to 320 | no | `160` | AAC bitrate in kbps for the new audio |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `video-louder`, `normalize-video-audio`, `video-quieter`.

## video-watermark

Burn a text or image watermark into every frame of a video, re-encoded as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source, where white is drawn at SDR white rather than at peak brightness

Stamp a label in the corner:

```bash
kimoyo video-watermark clip.mp4 --text Kimoyo -o out/marked.mp4
```

Put a logo in the top left corner:

```bash
kimoyo video-watermark clip.mp4 --image logo.png --position top-left -o out/logo.mp4
```

Over MCP (`run_tool`):

```json
{
  "name": "video-watermark",
  "arguments": {
    "input": "clip.mp4",
    "text": "Kimoyo",
    "output": "out/marked.mp4"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF |
| `text` | text, 1 to 2000 characters | no |  | Watermark text |
| `image` | path to an existing file | no |  | Watermark image, such as a logo with transparency |
| `position` | one of: bottom-right, bottom-left, top-right, top-left, center | no | `bottom-right` | Where the watermark sits |
| `size` | number, 1 to 100 | no |  | Size in percent: text height of the frame height (default 5), or image width of the frame width (default 20) |
| `opacity` | number, 0.05 to 1 | no | `0.8` | Opacity from 0 to 1 |
| `color` | text, 1 to 2000 characters | no | `#FFFFFF` | Text color |
| `weight` | one of: bold, regular | no | `bold` | Text weight |
| `codec` | one of: auto, h264, hevc | no | `auto` | Video codec: auto keeps an HDR (PQ or HLG) source as HEVC Main 10 through VideoToolbox on macOS and writes H.264 at 8 bits for everything else; h264 always writes H.264, with an HDR picture tone-mapped to SDR (BT.709); hevc works only on macOS |
| `quality` | one of: best, high, medium, low | no | `high` | Picture quality; higher keeps more detail and makes larger files |
| `speed` | one of: fast, balanced, quality, hardware | no | `balanced` | Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced) |
| `audio` | one of: keep, drop | no | `keep` | keep copies the soundtrack without re-encoding; drop removes it |
| `output` | output path | no |  | Output video file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `watermark-video`, `video-logo`.
