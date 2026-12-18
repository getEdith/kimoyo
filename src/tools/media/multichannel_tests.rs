use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::RegisterableAudioDecoder;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

use super::decode::Source;
use crate::output::Output;
use crate::spec::{ErrorKind, validate};

const RATE: u32 = 48_000;
const TONES: [f64; 8] = [
    500.0, 700.0, 900.0, 100.0, 1_100.0, 1_300.0, 1_500.0, 1_700.0,
];

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = super::tools()
        .into_iter()
        .find(|tool| tool.name == name)
        .unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn tones(channels: usize, seconds: f64) -> Vec<f32> {
    let frames = (f64::from(RATE) * seconds) as usize;
    let mut samples = Vec::with_capacity(frames * channels);
    for index in 0..frames {
        let t = index as f64 / f64::from(RATE);
        for tone in &TONES[..channels] {
            samples.push((0.25 * (2.0 * std::f64::consts::PI * tone * t).sin()) as f32);
        }
    }
    samples
}

fn wav_fixture(dir: &Path, channels: usize) -> PathBuf {
    let path = dir.join(format!("tones-{channels}.wav"));
    let spec = hound::WavSpec {
        channels: channels as u16,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec).unwrap();
    for sample in tones(channels, 1.0) {
        writer
            .write_sample((sample * 32_767.0).round() as i16)
            .unwrap();
    }
    writer.finalize().unwrap();
    path
}

fn goertzel(lane: &[f32], freq: f64) -> f64 {
    let coefficient = 2.0 * (2.0 * std::f64::consts::PI * freq / f64::from(RATE)).cos();
    let (mut previous, mut before) = (0.0f64, 0.0f64);
    for &sample in lane {
        let current = f64::from(sample) + coefficient * previous - before;
        before = previous;
        previous = current;
    }
    (previous * previous + before * before - coefficient * previous * before).max(0.0)
}

fn channel_tones(samples: &[f32], channels: usize) -> Vec<f64> {
    let frames = samples.len() / channels;
    let window = (frames / 4)..(frames * 3 / 4);
    (0..channels)
        .map(|channel| {
            let lane: Vec<f32> = window
                .clone()
                .map(|frame| samples[frame * channels + channel])
                .collect();
            TONES
                .iter()
                .copied()
                .max_by(|a, b| goertzel(&lane, *a).total_cmp(&goertzel(&lane, *b)))
                .unwrap()
        })
        .collect()
}

fn decode(path: &Path) -> (Source, Vec<f32>) {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    (source, samples)
}

fn assert_layout(path: &Path, channels: usize) {
    let (source, samples) = decode(path);
    assert_eq!(source.channels, channels, "{}", path.display());
    assert_eq!(
        channel_tones(&samples, channels),
        TONES[..channels].to_vec(),
        "{}",
        path.display()
    );
}

fn convert(input: &Path, format: &str, output: &Path) {
    run(
        "audio-converter",
        json!({ "input": input, "format": format, "output": output }),
    )
    .unwrap();
}

fn m4a_channel_configuration(path: &Path) -> u8 {
    let movie = super::mp4::read(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_audio()).unwrap();
    let config = super::mp4::sound_entry(track)
        .and_then(|entry| entry.decoder_config())
        .unwrap();
    rusty_aac::config::parse(&config).unwrap().channel_config
}

fn raw_decode(
    path: &Path,
    make: fn(&symphonia::core::codecs::audio::AudioCodecParameters) -> Box<dyn AudioDecoder>,
) -> (usize, Vec<f32>) {
    let stream = MediaSourceStream::new(
        Box::new(File::open(path).unwrap()),
        MediaSourceStreamOptions::default(),
    );
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .unwrap();
    let track = format.default_track(TrackType::Audio).unwrap();
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .unwrap()
        .audio()
        .unwrap()
        .clone();
    let mut decoder = make(&params);
    let mut samples = Vec::new();
    let mut channels = 0;
    let mut block = Vec::new();
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != track_id {
            continue;
        }
        let decoded = decoder.decode(&packet).unwrap();
        channels = decoded.spec().channels().count();
        block.resize(decoded.frames() * channels, 0.0f32);
        decoded.copy_to_slice_interleaved(&mut block);
        samples.extend_from_slice(&block);
    }
    (channels, samples)
}

fn kimoyo_aac(
    params: &symphonia::core::codecs::audio::AudioCodecParameters,
) -> Box<dyn AudioDecoder> {
    super::aac::AacDecoder::try_registry_new(params, &AudioDecoderOptions::default()).unwrap()
}

fn symphonia_aac(
    params: &symphonia::core::codecs::audio::AudioCodecParameters,
) -> Box<dyn AudioDecoder> {
    symphonia::default::codecs::AacDecoder::try_registry_new(
        params,
        &AudioDecoderOptions::default(),
    )
    .unwrap()
}

fn symphonia_alac(
    params: &symphonia::core::codecs::audio::AudioCodecParameters,
) -> Box<dyn AudioDecoder> {
    symphonia::default::codecs::AlacDecoder::try_registry_new(
        params,
        &AudioDecoderOptions::default(),
    )
    .unwrap()
}

fn symphonia_opus(
    params: &symphonia::core::codecs::audio::AudioCodecParameters,
) -> Box<dyn AudioDecoder> {
    symphonia_opus::OpusDecoder::try_registry_new(params, &AudioDecoderOptions::default()).unwrap()
}

fn in_order(order: &[usize]) -> Vec<f64> {
    order.iter().map(|&index| TONES[index]).collect()
}

#[test]
fn surround_aac_round_trips_with_every_channel_in_place() {
    let dir = tempfile::tempdir().unwrap();
    for (channels, configuration) in [(6, 6), (7, 0), (8, 7)] {
        let wav = wav_fixture(dir.path(), channels);
        let m4a = dir.path().join(format!("surround-{channels}.m4a"));
        convert(&wav, "aac", &m4a);
        assert_eq!(m4a_channel_configuration(&m4a), configuration);
        assert_layout(&m4a, channels);
        let (source, _) = decode(&m4a);
        assert_eq!(source.codec, "AAC");
        assert_eq!(source.rate, RATE);
        let adts = dir.path().join(format!("surround-{channels}.aac"));
        convert(&wav, "aac", &adts);
        let header = rusty_aac::parse_adts(&std::fs::read(&adts).unwrap()).unwrap();
        assert_eq!(header.channels, u16::from(configuration));
        assert_layout(&adts, channels);
    }
}

#[test]
fn seven_one_aac_keeps_the_timing_of_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let wav = wav_fixture(dir.path(), 8);
    let m4a = dir.path().join("timing.m4a");
    convert(&wav, "m4a", &m4a);
    let (source, samples) = decode(&m4a);
    let original = tones(8, 1.0);
    assert_eq!(samples.len(), original.len());
    let frames = samples.len() / 8;
    for channel in 0..8 {
        let lane = |data: &[f32]| -> Vec<f64> {
            (frames / 4..frames * 3 / 4)
                .map(|frame| f64::from(data[frame * 8 + channel]))
                .collect()
        };
        let (decoded, expected) = (lane(&samples), lane(&original));
        let error: f64 = decoded
            .iter()
            .zip(&expected)
            .map(|(a, b)| (a - b).powi(2))
            .sum();
        let energy: f64 = expected.iter().map(|value| value * value).sum();
        assert!(
            10.0 * (energy / error).log10() > 20.0,
            "channel {channel} drifted from the source"
        );
    }
    assert_eq!(source.channels, 8);
}

#[test]
fn decodes_every_default_aac_layout_from_an_independent_encoder() {
    let dir = tempfile::tempdir().unwrap();
    for channels in 3..=6usize {
        let mut encoder =
            oxideav_aac::encoder::StreamEncoder::new(oxideav_aac::encoder::EncoderConfig::new(
                RATE,
                channels as u8,
                96_000 * channels as u32,
            ))
            .unwrap();
        let samples: Vec<f64> = tones(channels, 1.0).into_iter().map(f64::from).collect();
        let path = dir.path().join(format!("independent-{channels}.aac"));
        let mut file = File::create(&path).unwrap();
        for hop in samples.chunks(1024 * channels) {
            file.write_all(&encoder.encode_frame_f64(hop).unwrap())
                .unwrap();
        }
        file.write_all(&encoder.finish().unwrap()).unwrap();
        drop(file);
        assert_layout(&path, channels);
    }
}

#[test]
fn stereo_and_mono_aac_decode_exactly_as_symphonia_does() {
    let dir = tempfile::tempdir().unwrap();
    for channels in [1, 2] {
        let wav = wav_fixture(dir.path(), channels);
        let m4a = dir.path().join(format!("plain-{channels}.m4a"));
        convert(&wav, "m4a", &m4a);
        let (ours_channels, ours) = raw_decode(&m4a, kimoyo_aac);
        let (theirs_channels, theirs) = raw_decode(&m4a, symphonia_aac);
        assert_eq!(ours_channels, channels);
        assert_eq!(ours_channels, theirs_channels);
        assert!(ours.len() >= RATE as usize * channels);
        assert_eq!(
            ours.iter().map(|value| value.to_bits()).collect::<Vec<_>>(),
            theirs
                .iter()
                .map(|value| value.to_bits())
                .collect::<Vec<_>>()
        );
        assert_layout(&m4a, channels);
    }
}

#[test]
fn surround_layouts_survive_every_output_format() {
    let dir = tempfile::tempdir().unwrap();
    for channels in [6, 8] {
        let wav = wav_fixture(dir.path(), channels);
        for (format, extension) in [
            ("wav", "wav"),
            ("flac", "flac"),
            ("alac", "m4a"),
            ("opus", "opus"),
        ] {
            let path = dir
                .path()
                .join(format!("out-{channels}-{format}.{extension}"));
            convert(&wav, format, &path);
            assert_layout(&path, channels);
            let reversed = dir
                .path()
                .join(format!("rev-{channels}-{format}.{extension}"));
            run(
                "reverse-audio",
                json!({ "input": path, "format": format, "output": reversed }),
            )
            .unwrap();
            assert_layout(&reversed, channels);
        }
    }
}

#[test]
fn wav_output_names_the_standard_speaker_mask() {
    let dir = tempfile::tempdir().unwrap();
    for (channels, mask) in [(6usize, 0x3Fu32), (8, 0x63F)] {
        let wav = wav_fixture(dir.path(), channels);
        let path = dir.path().join(format!("mask-{channels}.wav"));
        convert(&wav, "wav", &path);
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[20..22], &[0xFE, 0xFF]);
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), mask);
    }
}

#[test]
fn alac_and_opus_store_their_native_channel_order() {
    let dir = tempfile::tempdir().unwrap();
    let alac_six = dir.path().join("native-6.m4a");
    convert(&wav_fixture(dir.path(), 6), "alac", &alac_six);
    let (channels, samples) = raw_decode(&alac_six, symphonia_alac);
    assert_eq!(channels, 6);
    assert_eq!(channel_tones(&samples, 6), in_order(&[0, 1, 2, 3, 4, 5]));
    let alac_eight = dir.path().join("native-8.m4a");
    convert(&wav_fixture(dir.path(), 8), "alac", &alac_eight);
    let (channels, samples) = raw_decode(&alac_eight, symphonia_alac);
    assert_eq!(channels, 8);
    assert_eq!(
        channel_tones(&samples, 8),
        in_order(&[0, 1, 2, 3, 6, 7, 4, 5])
    );
    for (count, vorbis) in [
        (6usize, &[0usize, 2, 1, 4, 5, 3][..]),
        (8, &[0, 2, 1, 6, 7, 4, 5, 3]),
    ] {
        let opus = dir.path().join(format!("native-{count}.opus"));
        convert(&wav_fixture(dir.path(), count), "opus", &opus);
        let (channels, samples) = raw_decode(&opus, symphonia_opus);
        assert_eq!(channels, count);
        assert_eq!(channel_tones(&samples, count), in_order(vorbis));
    }
}

#[test]
fn six_one_aac_is_described_by_a_program_config_element() {
    let dir = tempfile::tempdir().unwrap();
    let wav = wav_fixture(dir.path(), 7);
    let m4a = dir.path().join("six-one.m4a");
    convert(&wav, "m4a", &m4a);
    let movie = super::mp4::read(&m4a).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_audio()).unwrap();
    let config = super::mp4::sound_entry(track)
        .and_then(|entry| entry.decoder_config())
        .unwrap();
    let stream = rusty_aac::config::parse(&config).unwrap();
    assert_eq!(stream.channel_config, 0);
    let pce = stream.pce.unwrap();
    assert_eq!(pce.channels(), 7);
    assert_eq!(pce.lfe.len(), 1);
    assert_layout(&m4a, 7);
}

#[test]
fn more_than_eight_channels_of_aac_are_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nine.wav");
    let spec = hound::WavSpec {
        channels: 9,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec).unwrap();
    for _ in 0..9 * 4_800 {
        writer.write_sample(0i16).unwrap();
    }
    writer.finalize().unwrap();
    let error = run(
        "audio-converter",
        json!({ "input": path, "format": "m4a", "output": dir.path().join("nine.m4a") }),
    )
    .err()
    .unwrap();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid);
    assert!(format!("{error:#}").contains("AAC output holds at most 8 channels (7.1)"));
}

fn amplitude(lane: &[f32], freq: f64) -> f64 {
    2.0 * goertzel(lane, freq).sqrt() / lane.len() as f64
}

fn lanes(samples: &[f32], channels: usize) -> Vec<Vec<f32>> {
    let frames = samples.len() / channels;
    (0..channels)
        .map(|channel| {
            (frames / 4..frames * 3 / 4)
                .map(|frame| samples[frame * channels + channel])
                .collect()
        })
        .collect()
}

fn expected_downmix(channels: usize) -> Vec<[f64; 3]> {
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let (left, right, centre, lfe) = ([1.0, 0.0, h], [0.0, 1.0, h], [h, h, 1.0], [0.0; 3]);
    let (left_surround, right_surround) = ([h, 0.0, 0.5], [0.0, h, 0.5]);
    let gains: Vec<[f64; 3]> = match channels {
        6 => vec![left, right, centre, lfe, left_surround, right_surround],
        7 => vec![
            left,
            right,
            centre,
            lfe,
            [0.5, 0.5, 0.5],
            left_surround,
            right_surround,
        ],
        _ => vec![
            left,
            right,
            centre,
            lfe,
            left_surround,
            right_surround,
            left_surround,
            right_surround,
        ],
    };
    let totals: Vec<f64> = (0..3)
        .map(|index| gains.iter().map(|gain| gain[index]).sum())
        .collect();
    gains
        .into_iter()
        .map(|gain| {
            [
                gain[0] / totals[0],
                gain[1] / totals[1],
                gain[2] / totals[2],
            ]
        })
        .collect()
}

fn downmixed(dir: &Path, input: &Path, channels: &str) -> Vec<f32> {
    let name = input.file_stem().unwrap().to_string_lossy().into_owned();
    let output = dir.join(format!("{name}-{channels}.wav"));
    run(
        "audio-converter",
        json!({ "input": input, "format": "wav", "bits": "32f", "channels": channels, "output": output }),
    )
    .unwrap();
    decode(&output).1
}

fn assert_gain(measured: f64, expected: f64, what: &str) {
    if expected == 0.0 {
        assert!(
            measured < 0.25 * 0.01,
            "{what}: {measured} should be silent"
        );
    } else {
        let difference = 20.0 * (measured / (0.25 * expected)).log10();
        assert!(difference.abs() < 0.1, "{what}: {difference:.2} dB off");
    }
}

#[test]
fn surround_downmix_keeps_every_speaker_at_the_standard_gain() {
    let dir = tempfile::tempdir().unwrap();
    for channels in [6, 7, 8] {
        let wav = wav_fixture(dir.path(), channels);
        let gains = expected_downmix(channels);
        assert!(gains[2][0] > 0.2, "the centre reaches the stereo pair");
        let stereo = lanes(&downmixed(dir.path(), &wav, "stereo"), 2);
        let mono = lanes(&downmixed(dir.path(), &wav, "mono"), 1);
        for (index, gain) in gains.iter().enumerate() {
            let tone = TONES[index];
            assert_gain(
                amplitude(&stereo[0], tone),
                gain[0],
                &format!("{channels}ch {tone} Hz left"),
            );
            assert_gain(
                amplitude(&stereo[1], tone),
                gain[1],
                &format!("{channels}ch {tone} Hz right"),
            );
            assert_gain(
                amplitude(&mono[0], tone),
                gain[2],
                &format!("{channels}ch {tone} Hz mono"),
            );
        }
    }
}

#[test]
fn full_scale_surround_downmix_never_clips() {
    let dir = tempfile::tempdir().unwrap();
    for channels in [6usize, 7, 8] {
        let path = dir.path().join(format!("loud-{channels}.wav"));
        let spec = hound::WavSpec {
            channels: channels as u16,
            sample_rate: RATE,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for index in 0..RATE as usize / 2 {
            let value = (2.0 * std::f64::consts::PI * 1_000.0 * index as f64 / f64::from(RATE))
                .sin() as f32;
            for _ in 0..channels {
                writer.write_sample(value).unwrap();
            }
        }
        writer.finalize().unwrap();
        for target in ["stereo", "mono"] {
            let samples = downmixed(dir.path(), &path, target);
            let peak = samples
                .iter()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
            assert!(peak <= 1.0, "{channels}ch to {target} peaks at {peak}");
            assert!(peak > 0.5, "{channels}ch to {target} keeps its level");
        }
    }
}

#[test]
fn joining_surround_files_to_stereo_keeps_the_centre() {
    let dir = tempfile::tempdir().unwrap();
    let wav = wav_fixture(dir.path(), 6);
    let output = dir.path().join("joined.wav");
    run(
        "audio-joiner",
        json!({ "input": [wav, wav], "channels": "stereo", "bits": "32f", "output": output }),
    )
    .unwrap();
    let (source, samples) = decode(&output);
    assert_eq!(source.channels, 2);
    let stereo = lanes(&samples, 2);
    let gains = expected_downmix(6);
    assert_gain(
        amplitude(&stereo[0], TONES[2]),
        gains[2][0],
        "joined centre left",
    );
    assert_gain(
        amplitude(&stereo[1], TONES[2]),
        gains[2][1],
        "joined centre right",
    );
}

#[test]
fn surround_soundtracks_extract_downmixed_for_stereo_formats() {
    let dir = tempfile::tempdir().unwrap();
    let picture = dir.path().join("picture.mp4");
    super::h264_fixture(&picture);
    let scored = dir.path().join("scored.mp4");
    run(
        "video-add-audio",
        json!({ "input": picture, "audio": wav_fixture(dir.path(), 6), "output": scored }),
    )
    .unwrap();
    let refused = run(
        "extract-audio",
        json!({ "input": scored, "format": "mp3", "output": dir.path().join("six.mp3") }),
    )
    .unwrap_err();
    assert!(format!("{refused:#}").contains("MP3 holds at most 2 channels"));
    let mp3 = run(
        "extract-audio",
        json!({ "input": scored, "format": "mp3", "channels": "stereo", "output": dir.path().join("pair.mp3") }),
    )
    .unwrap();
    assert_eq!(decode(&mp3.files[0]).0.channels, 2);
    let wav = run(
        "extract-audio",
        json!({ "input": scored, "format": "wav", "bits": "32f", "channels": "stereo", "output": dir.path().join("pair.wav") }),
    )
    .unwrap();
    let (source, samples) = decode(&wav.files[0]);
    assert_eq!(source.channels, 2);
    let pair = lanes(&samples, 2);
    let soundtrack = lanes(&decode(&scored).1, 6);
    let centre = amplitude(&soundtrack[2], TONES[2]);
    let gains = expected_downmix(6);
    for (index, lane) in pair.iter().enumerate() {
        let level = 20.0 * (amplitude(lane, TONES[2]) / (centre * gains[2][index])).log10();
        assert!(level.abs() < 1.0, "centre {level:.2} dB off");
    }
}
