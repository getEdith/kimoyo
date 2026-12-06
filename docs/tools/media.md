# Audio and video

34 tools.

- [`audio-bpm`](#audio-bpm): Estimate the tempo of music in beats per minute
- [`audio-channels`](#audio-channels): Mix to mono, duplicate to stereo, swap left and right, or extract one channel
- [`audio-converter`](#audio-converter): Convert MP3, M4A, Ogg, FLAC, AIFF or a video's audio to WAV (16/24/32-bit float) or FLAC, optionally resampled
- [`audio-fade`](#audio-fade): Add a fade-in and/or fade-out to an audio file
- [`audio-filter`](#audio-filter): Filter or equalize audio: low-pass, high-pass, band-pass, notch, peaking and shelving EQ
- [`audio-inspector`](#audio-inspector): Show an audio file's format, codec, duration, sample rate, channels, bit depth, bitrate, peak, RMS, loudness and tags
- [`audio-joiner`](#audio-joiner): Join several audio files into one, with gaps or crossfades, resampling to a common rate
- [`audio-loop`](#audio-loop): Repeat audio a number of times or until it fills a length, with optional gaps
- [`audio-mix`](#audio-mix): Mix several audio files on top of each other, with a gain and start time for each
- [`audio-pitch`](#audio-pitch): Shift the pitch of audio by semitones while keeping its length
- [`audio-silence-detect`](#audio-silence-detect): Find the silent stretches of a recording and report where each starts and ends
- [`audio-spectrogram`](#audio-spectrogram): Render a spectrogram PNG and find the dominant frequency and its musical note
- [`audio-speed`](#audio-speed): Speed up or slow down audio like a tape: pitch follows the speed
- [`audio-split`](#audio-split): Split audio into parts of a fixed length, or at every pause
- [`audio-tempo`](#audio-tempo): Change the tempo of audio while keeping its pitch (WSOLA time-stretch)
- [`audio-trimmer`](#audio-trimmer): Cut a section out of an audio file by start and end time, with optional fades
- [`audio-volume`](#audio-volume): Make audio louder or quieter by a gain in dB, with optional fades
- [`audio-waveform`](#audio-waveform): Render a waveform image (PNG or SVG) of an audio file
- [`binaural-beats`](#binaural-beats): Generate stereo binaural beats: slightly different tones in each ear
- [`dtmf-generator`](#dtmf-generator): Generate telephone keypad (DTMF) tones for a number; a comma is a half-second pause
- [`extract-audio`](#extract-audio): Save a video's soundtrack as WAV or FLAC (decoded, with optional trim and fades) or copy it losslessly to M4A
- [`frequency-sweep`](#frequency-sweep): Generate a sine sweep gliding between two frequencies, to test speakers and hearing
- [`metronome`](#metronome): Generate an accurate metronome click track with accented downbeats, 30 to 260 BPM
- [`mute-video`](#mute-video): Remove the audio from an MP4/MOV video losslessly, without re-encoding
- [`noise-generator`](#noise-generator): Generate white, pink or brown noise for focus, sleep or acoustic testing
- [`normalize-audio`](#normalize-audio): Set the level so the loudest peak or the integrated loudness (LUFS) hits a target
- [`remove-silence`](#remove-silence): Cut long pauses and silent starts and ends out of audio
- [`reverse-audio`](#reverse-audio): Reverse audio so it plays backwards
- [`tone-generator`](#tone-generator): Generate a sine, square, sawtooth or triangle tone at any frequency
- [`video-concat`](#video-concat): Join MP4/MOV videos end to end losslessly; every file must share the same codecs and encoding settings
- [`video-inspector`](#video-inspector): Show an MP4/MOV video's duration, tracks, codecs, resolution, frame rate, bitrate, rotation and creation time
- [`video-rotate`](#video-rotate): Rotate or mirror an MP4/MOV video losslessly by setting its display matrix
- [`video-speed`](#video-speed): Speed up or slow down an MP4/MOV video by rescaling its timestamps; the audio is time-stretched with its pitch kept
- [`video-trim`](#video-trim): Cut a clip out of an MP4/MOV video losslessly, without re-encoding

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `min_bpm` | number, 30 to 300 | no | `70` | Slowest tempo to consider |
| `max_bpm` | number, 30 to 300 | no | `180` | Fastest tempo to consider |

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `mode` | one of: mono, left, right, stereo, swap | yes |  | mono mixes all channels, left/right keep one channel as mono, stereo makes dual-mono stereo, swap exchanges left and right |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `stereo-to-mono`, `mono-to-stereo`, `swap-channels`, `extract-left-channel`, `extract-right-channel`.

## audio-converter

Convert MP3, M4A, Ogg, FLAC, AIFF or a video's audio to WAV (16/24/32-bit float) or FLAC, optionally resampled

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `rate` | integer, 8000 to 192000 | no |  | Output sample rate in Hz; defaults to the source rate |
| `channels` | one of: keep, mono, stereo | no | `keep` | Channel layout of the output |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `audio-to-wav`, `mp3-to-wav`, `m4a-to-wav`, `ogg-to-wav`, `flac-to-wav`, `aiff-to-wav`, `wav-to-flac`, `audio-to-flac`, `audio-resampler`.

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds |
| `curve` | one of: linear, equal-power, exponential, logarithmic | no | `linear` | Fade shape |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `mode` | one of: lowpass, highpass, bandpass, notch, peak, lowshelf, highshelf | yes |  | Filter type; peak and the shelves boost or cut by `gain_db` |
| `frequency` | number, 10 to 96000 | no | `1000` | Cutoff or center frequency in Hz; below half the sample rate |
| `q` | number, 0.1 to 20 | no | `0.707` | Resonance (Q); 0.707 is flat, higher is narrower |
| `gain_db` | number, -30 to 30 | no | `0` | Boost (positive) or cut (negative) in dB for peak and shelf modes |
| `stages` | integer, 1 to 8 | no | `1` | Run the filter this many times for a steeper slope (12 dB per octave each) |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `low-pass-filter`, `high-pass-filter`, `band-pass-filter`, `notch-filter`, `audio-equalizer`, `bass-boost`, `treble-boost`.

## audio-inspector

Show an audio file's format, codec, duration, sample rate, channels, bit depth, bitrate, peak, RMS, loudness and tags

Inspect a WAV file:

```bash
kimoyo audio-inspector voice.wav
```

Inspect a mono recording:

```bash
kimoyo audio-inspector intro.wav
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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |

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
    "inputs": [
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
| `inputs` | 2 to 100 paths to existing files | yes |  | Audio files to join, in order |
| `gap` | number, 0 to 60 | no | `0` | Silence between files in seconds |
| `crossfade` | number, 0 to 30 | no | `0` | Overlap between files in seconds, with an equal-power crossfade |
| `rate` | integer, 8000 to 192000 | no |  | Output sample rate in Hz; defaults to the highest input rate |
| `channels` | one of: keep, mono, stereo | no | `keep` | Channel layout of the output; keep uses the most channels of any input |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `times` | integer, 2 to 1000 | no |  | How many times to play it in total |
| `duration` | number, 0.01 to 86400 | no |  | Fill this many seconds instead, cutting the last repeat |
| `gap` | number, 0 to 60 | no | `0` | Silence between repeats in seconds |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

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
    "inputs": [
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
| `inputs` | 2 to 16 paths to existing files | yes |  | Audio files to mix |
| `gains` | list of 1 to 16 strings | no |  | Gain in dB for each input, in order, like 0,-12 |
| `offsets` | list of 1 to 16 strings | no |  | Start time in seconds for each input, in order, like 0,2.5 |
| `length` | one of: longest, shortest, first | no | `longest` | End with the longest input, the shortest, or the first |
| `rate` | integer, 8000 to 192000 | no |  | Output sample rate in Hz; defaults to the highest input rate |
| `channels` | one of: keep, mono, stereo | no | `keep` | Channel layout of the output; keep uses the most channels of any input |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `audio-overlay`, `mix-audio`, `add-background-music`.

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `semitones` | number, -24 to 24 | yes |  | Pitch shift in semitones; 12 is one octave up |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `threshold_db` | number, -90 to -10 | no | `-45` | Level below which audio counts as silence, in dBFS |
| `min_silence` | number, 0.05 to 60 | no | `0.5` | Shortest pause that counts, in seconds |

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `width` | integer, 100 to 8000 | no | `1200` | Image width in pixels |
| `height` | integer, 64 to 4000 | no | `512` | Image height in pixels |
| `fft_size` | one of: 512, 1024, 2048, 4096, 8192 | no | `4096` | FFT window size in samples; larger sizes resolve frequencies more finely |
| `scale` | one of: log, linear | no | `log` | Frequency axis |
| `min_freq` | number, 0 to 20000 | no | `20` | Lowest frequency shown in Hz |
| `max_freq` | number, 100 to 96000 | no |  | Highest frequency shown in Hz; defaults to half the sample rate |
| `range_db` | number, 30 to 150 | no | `90` | Dynamic range shown, in dB below the loudest point |
| `palette` | one of: magma, viridis, gray | no | `magma` | Color palette |
| `output` | output path | no |  | Output PNG file, or a folder |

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `speed` | number, 0.25 to 4 | yes |  | Speed factor; 2 is twice as fast and an octave higher |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `mode` | one of: time, silence | no | `time` | time cuts every `segment` seconds; silence cuts at each pause and drops it |
| `segment` | number, 0.1 to 86400 | no | `60` | Length of each part in seconds (time mode) |
| `threshold_db` | number, -90 to -10 | no | `-45` | Level below which audio counts as silence, in dBFS |
| `min_silence` | number, 0.05 to 60 | no | `0.5` | Shortest pause that counts, in seconds |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Folder for the parts (default: a new folder beside the input) |

Writes files.

Aliases: `audio-splitter`, `split-audio-by-silence`.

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `tempo` | number, 0.25 to 4 | yes |  | Tempo factor; 1.5 is 50% faster, 0.75 is 25% slower |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `change-tempo`, `time-stretch`.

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `start` | number, 0 to 86400 | no | `0` | Start time in seconds |
| `end` | number, 0.001 to 86400 | no |  | End time in seconds; defaults to the end of the file |
| `duration` | number, 0.001 to 86400 | no |  | Length to keep in seconds, instead of `end` |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds |
| `curve` | one of: linear, equal-power, exponential, logarithmic | no | `linear` | Fade shape |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `gain_db` | number, -60 to 40 | yes |  | Gain in decibels; negative values make it quieter |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds |
| `curve` | one of: linear, equal-power, exponential, logarithmic | no | `linear` | Fade shape |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `change-audio-volume`, `volume-booster`, `audio-gain`.

## audio-waveform

Render a waveform image (PNG or SVG) of an audio file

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `format` | one of: png, svg | no |  | Image format; defaults to the output file's extension, otherwise PNG |
| `width` | integer, 100 to 10000 | no | `1800` | Image width in pixels |
| `height` | integer, 40 to 4000 | no | `280` | Image height in pixels |
| `color` | text, 3 to 40 characters | no | `#4f46e5` | Waveform color, any CSS color |
| `background` | text, 3 to 40 characters | no | `#ffffff` | Background color, any CSS color or `transparent` |
| `channels` | one of: mixed, separate | no | `mixed` | Draw one mixed waveform or one lane per channel |
| `output` | output path | no |  | Output image file (.png or .svg), or a folder |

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
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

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
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `dtmf-tones`.

## extract-audio

Save a video's soundtrack as WAV or FLAC (decoded, with optional trim and fades) or copy it losslessly to M4A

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
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V or 3GP |
| `format` | one of: wav, flac, aiff, m4a | no |  | wav, flac or aiff decode the audio; m4a copies the original audio track without re-encoding |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `start` | number, 0 to 86400 | no | `0` | Start time in seconds |
| `end` | number, 0.001 to 86400 | no |  | End time in seconds; defaults to the end |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds (not with m4a) |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds (not with m4a) |
| `output` | output path | no |  | Output audio file (.wav, .flac, .aiff or .m4a), or a folder |

Writes files.

Aliases: `video-to-audio`, `mp4-to-wav`, `mp4-to-m4a`, `video-to-wav`.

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
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `sine-sweep`, `chirp-generator`.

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
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `click-track`, `online-metronome`.

## mute-video

Remove the audio from an MP4/MOV video losslessly, without re-encoding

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
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V or 3GP |
| `output` | output path | no |  | Output video file, or a folder |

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
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `white-noise`, `pink-noise`, `brown-noise`.

## normalize-audio

Set the level so the loudest peak or the integrated loudness (LUFS) hits a target

Peak to -1 dBFS:

```bash
kimoyo normalize-audio voice.wav -o out/normalized.wav
```

Loudness to -16 LUFS:

```bash
kimoyo normalize-audio voice.wav --mode loudness --target-lufs -16 -o out/podcast.wav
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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `mode` | one of: peak, loudness | no | `peak` | Normalize the sample peak or the EBU R128 integrated loudness |
| `target_db` | number, -60 to 0 | no | `-1` | Peak target in dBFS (peak mode) |
| `target_lufs` | number, -60 to -5 | no | `-14` | Loudness target in LUFS (loudness mode) |
| `ceiling_db` | number, -20 to 0 | no | `-1` | Highest allowed peak in dBFS in loudness mode; the gain is reduced to respect it |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `threshold_db` | number, -90 to -10 | no | `-45` | Level below which audio counts as silence, in dBFS |
| `min_silence` | number, 0.05 to 60 | no | `0.5` | Only remove pauses at least this long, in seconds |
| `padding` | number, 0 to 2 | no | `0.1` | Silence kept on each side of a cut, in seconds |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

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
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `audio-reverser`.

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
| `format` | one of: wav, flac, aiff | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .aiff), or a folder |

Writes files.

Aliases: `sine-wave-generator`, `square-wave-generator`, `sawtooth-wave-generator`, `triangle-wave-generator`, `test-tone`.

## video-concat

Join MP4/MOV videos end to end losslessly; every file must share the same codecs and encoding settings

Join two clips:

```bash
kimoyo video-concat clip.mov clip.mov -o out/joined.mov
```

Over MCP (`run_tool`):

```json
{
  "name": "video-concat",
  "arguments": {
    "inputs": [
      "clip.mov",
      "clip.mov"
    ],
    "output": "out/joined.mov"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `inputs` | 2 to 100 paths to existing files | yes |  | Videos to join, in order |
| `output` | output path | no |  | Output video file, or a folder |

Writes files.

Aliases: `video-joiner`, `merge-videos`, `mp4-joiner`.

## video-inspector

Show an MP4/MOV video's duration, tracks, codecs, resolution, frame rate, bitrate, rotation and creation time

Inspect a MOV file:

```bash
kimoyo video-inspector clip.mov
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
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V or 3GP |

Aliases: `video-info`, `video-metadata`, `mp4-inspector`.

## video-rotate

Rotate or mirror an MP4/MOV video losslessly by setting its display matrix

Rotate 90 degrees clockwise:

```bash
kimoyo video-rotate clip.mov --rotate 90 -o out/rotated.mov
```

Mirror horizontally:

```bash
kimoyo video-rotate clip.mov --rotate 0 --flip horizontal -o out/mirrored.mov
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
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V or 3GP |
| `rotate` | one of: 0, 90, 180, 270 | no | `90` | Clockwise rotation in degrees |
| `flip` | one of: none, horizontal, vertical | no | `none` | Mirror the picture |
| `absolute` | boolean | no | `false` | Replace the current orientation instead of adding to it |
| `output` | output path | no |  | Output video file, or a folder |

Writes files.

Aliases: `rotate-video`, `flip-video`, `mirror-video`.

## video-speed

Speed up or slow down an MP4/MOV video by rescaling its timestamps; the audio is time-stretched with its pitch kept

Twice as fast without sound:

```bash
kimoyo video-speed clip.mov --speed 2 --audio drop -o out/fast.mov
```

Half speed, pitch kept:

```bash
kimoyo video-speed clip.mov --speed 0.5 -o out/slow.mov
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
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V or 3GP |
| `speed` | number, 0.25 to 4 | yes |  | Speed factor; 2 is twice as fast |
| `audio` | one of: keep, drop | no | `keep` | keep time-stretches the soundtrack (pitch kept) into 16-bit PCM in a .mov file; drop removes it |
| `output` | output path | no |  | Output video file, or a folder |

Writes files.

Aliases: `change-video-speed`, `speed-up-video`, `slow-motion-video`.

## video-trim

Cut a clip out of an MP4/MOV video losslessly, without re-encoding

Cut from 1.5 s to 2.5 s:

```bash
kimoyo video-trim clip.mov --start 1.5 --end 2.5 -o out/cut.mov
```

Start on the previous keyframe:

```bash
kimoyo video-trim clip.mov --start 1.5 --duration 1 --start-mode keyframe -o out/keyframe.mov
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
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V or 3GP |
| `start` | number, 0 to 86400 | no | `0` | Start time in seconds |
| `end` | number, 0.001 to 86400 | no |  | End time in seconds; defaults to the end |
| `duration` | number, 0.001 to 86400 | no |  | Length to keep in seconds, instead of `end` |
| `start_mode` | one of: exact, keyframe | no | `exact` | exact starts at `start` using an edit list (frames back to the previous keyframe are stored but hidden); keyframe moves the start back to that keyframe |
| `output` | output path | no |  | Output video file, or a folder |

Writes files.

Aliases: `trim-video`, `video-cutter`, `mp4-cutter`.
