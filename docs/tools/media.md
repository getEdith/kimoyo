# Audio and video

27 tools.

- [`audio-channels`](#audio-channels): Mix to mono, duplicate to stereo, swap left and right, or extract one channel
- [`audio-converter`](#audio-converter): Convert MP3, M4A, Ogg, FLAC, AIFF or a video's audio to WAV (16/24/32-bit float) or FLAC, optionally resampled
- [`audio-fade`](#audio-fade): Add a fade-in and/or fade-out to an audio file
- [`audio-inspector`](#audio-inspector): Show an audio file's format, codec, duration, sample rate, channels, bit depth, bitrate, peak, RMS, loudness and tags
- [`audio-joiner`](#audio-joiner): Join several audio files into one, with gaps or crossfades, resampling to a common rate
- [`audio-pitch`](#audio-pitch): Shift the pitch of audio by semitones while keeping its length
- [`audio-spectrogram`](#audio-spectrogram): Render a spectrogram PNG and find the dominant frequency and its musical note
- [`audio-speed`](#audio-speed): Speed up or slow down audio like a tape: pitch follows the speed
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
- [`video-inspector`](#video-inspector): Show an MP4/MOV video's duration, tracks, codecs, resolution, frame rate, bitrate, rotation and creation time
- [`video-rotate`](#video-rotate): Rotate or mirror an MP4/MOV video losslessly by setting its display matrix
- [`video-speed`](#video-speed): Speed up or slow down an MP4/MOV video by rescaling its timestamps; the audio is time-stretched with its pitch kept
- [`video-trim`](#video-trim): Cut a clip out of an MP4/MOV video losslessly, without re-encoding

## audio-channels

Mix to mono, duplicate to stereo, swap left and right, or extract one channel

```bash
kimoyo audio-channels <file> --mode mono
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `mode` | one of: mono, left, right, stereo, swap | yes |  | mono mixes all channels, left/right keep one channel as mono, stereo makes dual-mono stereo, swap exchanges left and right |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `stereo-to-mono`, `mono-to-stereo`, `swap-channels`, `extract-left-channel`, `extract-right-channel`.

## audio-converter

Convert MP3, M4A, Ogg, FLAC, AIFF or a video's audio to WAV (16/24/32-bit float) or FLAC, optionally resampled

```bash
kimoyo audio-converter <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `rate` | integer, 8000 to 192000 | no |  | Output sample rate in Hz; defaults to the source rate |
| `channels` | one of: keep, mono, stereo | no | `keep` | Channel layout of the output |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `audio-to-wav`, `mp3-to-wav`, `m4a-to-wav`, `ogg-to-wav`, `flac-to-wav`, `aiff-to-wav`, `wav-to-flac`, `audio-to-flac`, `audio-resampler`.

## audio-fade

Add a fade-in and/or fade-out to an audio file

```bash
kimoyo audio-fade <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds |
| `curve` | one of: linear, equal-power, exponential, logarithmic | no | `linear` | Fade shape |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `fade-in-audio`, `fade-out-audio`.

## audio-inspector

Show an audio file's format, codec, duration, sample rate, channels, bit depth, bitrate, peak, RMS, loudness and tags

```bash
kimoyo audio-inspector <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |

Aliases: `audio-info`, `audio-metadata`, `audio-analyzer`, `loudness-meter`.

## audio-joiner

Join several audio files into one, with gaps or crossfades, resampling to a common rate

```bash
kimoyo audio-joiner <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `inputs` | 2 to 100 paths to existing files | yes |  | Audio files to join, in order |
| `gap` | number, 0 to 60 | no | `0` | Silence between files in seconds |
| `crossfade` | number, 0 to 30 | no | `0` | Overlap between files in seconds, with an equal-power crossfade |
| `rate` | integer, 8000 to 192000 | no |  | Output sample rate in Hz; defaults to the highest input rate |
| `channels` | one of: keep, mono, stereo | no | `keep` | Channel layout of the output; keep uses the most channels of any input |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `audio-merger`, `merge-audio`, `mp3-joiner`.

## audio-pitch

Shift the pitch of audio by semitones while keeping its length

```bash
kimoyo audio-pitch <file> --semitones 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `semitones` | number, -24 to 24 | yes |  | Pitch shift in semitones; 12 is one octave up |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `pitch-shifter`, `change-pitch`.

## audio-spectrogram

Render a spectrogram PNG and find the dominant frequency and its musical note

```bash
kimoyo audio-spectrogram <file>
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

```bash
kimoyo audio-speed <file> --speed 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `speed` | number, 0.25 to 4 | yes |  | Speed factor; 2 is twice as fast and an octave higher |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `change-audio-speed`, `nightcore`, `slowed-audio`.

## audio-tempo

Change the tempo of audio while keeping its pitch (WSOLA time-stretch)

```bash
kimoyo audio-tempo <file> --tempo 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `tempo` | number, 0.25 to 4 | yes |  | Tempo factor; 1.5 is 50% faster, 0.75 is 25% slower |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `change-tempo`, `time-stretch`.

## audio-trimmer

Cut a section out of an audio file by start and end time, with optional fades

```bash
kimoyo audio-trimmer <file>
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
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `audio-cutter`, `trim-audio`, `mp3-cutter`, `ringtone-maker`.

## audio-volume

Make audio louder or quieter by a gain in dB, with optional fades

```bash
kimoyo audio-volume <file> --gain-db 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `gain_db` | number, -60 to 40 | yes |  | Gain in decibels; negative values make it quieter |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds |
| `curve` | one of: linear, equal-power, exponential, logarithmic | no | `linear` | Fade shape |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `change-audio-volume`, `volume-booster`, `audio-gain`.

## audio-waveform

Render a waveform image (PNG or SVG) of an audio file

```bash
kimoyo audio-waveform <file>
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

```bash
kimoyo binaural-beats
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `base_freq` | number, 20 to 1500 | no | `200` | Carrier frequency in Hz, centered between the ears |
| `beat_freq` | number, 0.5 to 40 | no | `10` | Beat frequency in Hz: the difference between left and right |
| `duration` | number, 1 to 3600 | no | `60` | Length in seconds |
| `volume_db` | number, -60 to 0 | no | `-6` | Peak level in dBFS |
| `fade` | number, 0 to 60 | no | `2` | Fade-in and fade-out length in seconds |
| `rate` | integer, 8000 to 192000 | no | `44100` | Sample rate in Hz |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

## dtmf-generator

Generate telephone keypad (DTMF) tones for a number; a comma is a half-second pause

```bash
kimoyo dtmf-generator --digits "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `digits` | text, 1 to 200 characters | yes |  | Keys to dial: 0-9, \*, #, A-D, and commas for pauses |
| `tone` | number, 0.04 to 2 | no | `0.15` | Length of each tone in seconds |
| `gap` | number, 0.02 to 2 | no | `0.1` | Silence between tones in seconds |
| `volume_db` | number, -60 to 0 | no | `-6` | Peak level in dBFS |
| `rate` | integer, 8000 to 192000 | no | `44100` | Sample rate in Hz |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `dtmf-tones`.

## extract-audio

Save a video's soundtrack as WAV or FLAC (decoded, with optional trim and fades) or copy it losslessly to M4A

```bash
kimoyo extract-audio <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V or 3GP |
| `format` | one of: wav, flac, m4a | no |  | wav or flac decode the audio; m4a copies the original audio track without re-encoding |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `start` | number, 0 to 86400 | no | `0` | Start time in seconds |
| `end` | number, 0.001 to 86400 | no |  | End time in seconds; defaults to the end |
| `fade_in` | number, 0 to 60 | no | `0` | Fade-in length in seconds (wav and flac only) |
| `fade_out` | number, 0 to 60 | no | `0` | Fade-out length in seconds (wav and flac only) |
| `output` | output path | no |  | Output audio file (.wav, .flac or .m4a), or a folder |

Writes files.

Aliases: `video-to-audio`, `mp4-to-wav`, `mp4-to-m4a`, `video-to-wav`.

## frequency-sweep

Generate a sine sweep gliding between two frequencies, to test speakers and hearing

```bash
kimoyo frequency-sweep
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
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `sine-sweep`, `chirp-generator`.

## metronome

Generate an accurate metronome click track with accented downbeats, 30 to 260 BPM

```bash
kimoyo metronome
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
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `click-track`, `online-metronome`.

## mute-video

Remove the audio from an MP4/MOV video losslessly, without re-encoding

```bash
kimoyo mute-video <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V or 3GP |
| `output` | output path | no |  | Output video file, or a folder |

Writes files.

Aliases: `remove-audio-from-video`, `silent-video`.

## noise-generator

Generate white, pink or brown noise for focus, sleep or acoustic testing

```bash
kimoyo noise-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `color` | one of: white, pink, brown | no | `white` | Noise color |
| `duration` | number, 0.01 to 3600 | no | `30` | Length in seconds |
| `volume_db` | number, -60 to 0 | no | `-6` | Peak level in dBFS |
| `channels` | one of: mono, stereo | no | `stereo` | Mono, or independent noise in each stereo channel |
| `seed` | integer, 0 to 4294967295 | no |  | Random seed for a reproducible result |
| `rate` | integer, 8000 to 192000 | no | `44100` | Sample rate in Hz |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `white-noise`, `pink-noise`, `brown-noise`.

## normalize-audio

Set the level so the loudest peak or the integrated loudness (LUFS) hits a target

```bash
kimoyo normalize-audio <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `mode` | one of: peak, loudness | no | `peak` | Normalize the sample peak or the EBU R128 integrated loudness |
| `target_db` | number, -60 to 0 | no | `-1` | Peak target in dBFS (peak mode) |
| `target_lufs` | number, -60 to -5 | no | `-14` | Loudness target in LUFS (loudness mode) |
| `ceiling_db` | number, -20 to 0 | no | `-1` | Highest allowed peak in dBFS in loudness mode; the gain is reduced to respect it |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `audio-normalizer`, `loudness-normalizer`, `lufs-normalizer`.

## remove-silence

Cut long pauses and silent starts and ends out of audio

```bash
kimoyo remove-silence <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `threshold_db` | number, -90 to -10 | no | `-45` | Level below which audio counts as silence, in dBFS |
| `min_silence` | number, 0.05 to 60 | no | `0.5` | Only remove pauses at least this long, in seconds |
| `padding` | number, 0 to 2 | no | `0.1` | Silence kept on each side of a cut, in seconds |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `silence-remover`, `trim-silence`.

## reverse-audio

Reverse audio so it plays backwards

```bash
kimoyo reverse-audio <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, AIFF, CAF, MKV/WebM audio, or the audio track of an MP4/MOV video |
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `audio-reverser`.

## tone-generator

Generate a sine, square, sawtooth or triangle tone at any frequency

```bash
kimoyo tone-generator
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
| `format` | one of: wav, flac | no |  | Output format; defaults to the output file's extension, otherwise WAV |
| `bits` | one of: auto, 16, 24, 32f | no | `auto` | Sample format; auto keeps the source depth where it can (16-bit for lossy sources) |
| `output` | output path | no |  | Output audio file (.wav or .flac), or a folder |

Writes files.

Aliases: `sine-wave-generator`, `square-wave-generator`, `sawtooth-wave-generator`, `triangle-wave-generator`, `test-tone`.

## video-inspector

Show an MP4/MOV video's duration, tracks, codecs, resolution, frame rate, bitrate, rotation and creation time

```bash
kimoyo video-inspector <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Video file: MP4, MOV, M4V or 3GP |

Aliases: `video-info`, `video-metadata`, `mp4-inspector`.

## video-rotate

Rotate or mirror an MP4/MOV video losslessly by setting its display matrix

```bash
kimoyo video-rotate <file>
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

```bash
kimoyo video-speed <file> --speed 1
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

```bash
kimoyo video-trim <file>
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
