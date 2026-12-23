use std::path::{Path, PathBuf};

use super::h264::{Clip, Decoding, Frames, Picture};
use super::wide_picture::{Image, Subsampling};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn eight_bit(clip: &Clip) -> Vec<(usize, Picture)> {
    let jobs = clip.range_jobs(&clip.order, 2, false).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
        let mut out = Vec::new();
        while let Some(item) = frames.next()? {
            out.push(item);
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(target_os = "macos")]
fn hardware_or_software(hevc: bool) -> &'static str {
    if super::vt_decode::hardware_decodes(hevc) {
        "videotoolbox"
    } else {
        "software"
    }
}

#[cfg(target_os = "macos")]
fn decode(path: &Path, decoding: Decoding) -> (Vec<(usize, Picture)>, &'static str) {
    let clip = Clip::open(path).unwrap();
    clip.set_decoding(decoding);
    let frames = eight_bit(&clip);
    (frames, clip.decoder())
}

fn full_depth(path: &Path, decoding: Decoding) -> (Vec<(usize, Image)>, &'static str) {
    let clip = Clip::open(path).unwrap();
    clip.set_decoding(decoding);
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    let frames = clip
        .run_full_depth(&jobs, 1, &|_, frames: &mut Frames<'_, Image>| {
            let mut out = Vec::new();
            while let Some(item) = frames.next()? {
                out.push(item);
            }
            Ok(out)
        })
        .unwrap()
        .into_iter()
        .flatten()
        .collect();
    (frames, clip.decoder())
}

#[cfg(target_os = "macos")]
fn same_pictures(name: &str, left: &[(usize, Picture)], right: &[(usize, Picture)]) {
    assert_eq!(left.len(), right.len(), "{name}: frame count");
    for ((index, picture), (other_index, other)) in left.iter().zip(right) {
        assert_eq!(index, other_index, "{name}: display order");
        assert_eq!(
            (picture.width, picture.height),
            (other.width, other.height),
            "{name}: frame {index} size"
        );
        assert!(picture.y == other.y, "{name}: frame {index} luma differs");
        assert!(picture.u == other.u, "{name}: frame {index} Cb differs");
        assert!(picture.v == other.v, "{name}: frame {index} Cr differs");
    }
}

#[test]
fn the_decoding_switch_reads_the_environment_setting() {
    for off in ["0", "off", " false ", "no"] {
        assert_eq!(Decoding::parse(Some(off)), Decoding::Software, "{off}");
    }
    for on in ["1", "on", ""] {
        assert_eq!(Decoding::parse(Some(on)), Decoding::Auto, "{on}");
    }
    assert_eq!(Decoding::parse(None), Decoding::Auto);
}

#[test]
fn the_software_switch_keeps_every_frame_on_the_software_decoders() {
    for name in ["tiny-h264.mp4", "tiny-hevc.mp4"] {
        let clip = Clip::open(&fixture(name)).unwrap();
        clip.set_decoding(Decoding::Software);
        assert_eq!(clip.decoding(), Decoding::Software);
        let frames = eight_bit(&clip);
        assert_eq!(clip.decoder(), "software", "{name}");
        assert!(!clip.fell_back(), "{name}");
        let order: Vec<usize> = frames.iter().map(|(index, _)| *index).collect();
        assert_eq!(order, clip.order, "{name}");
    }
}

#[test]
fn hevc_422_stays_on_the_software_decoder_at_full_depth() {
    let (frames, decoder) = full_depth(&fixture("tiny-hevc-422.mov"), Decoding::Hardware);
    assert_eq!(decoder, "software");
    assert!(!frames.is_empty());
    for (index, image) in &frames {
        let Image::Wide(picture) = image else {
            panic!("frame {index} lost its depth");
        };
        assert_eq!(picture.depth, 10);
        assert_eq!(picture.subsampling, Subsampling::Yuv422);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn videotoolbox_decodes_h264_and_hevc_exactly_like_the_software_decoders() {
    for name in [
        "tiny-h264.mp4",
        "tiny-hevc.mp4",
        "tiny-h264-aac.mp4",
        "tiny-fragmented.mp4",
        "tiny-h264-flac.mkv",
        "annexb-h264.avi",
        "chrome-h264.webm",
    ] {
        let (software, decoder) = decode(&fixture(name), Decoding::Software);
        assert_eq!(decoder, "software", "{name}");
        let (hardware, decoder) = decode(&fixture(name), Decoding::Hardware);
        assert_eq!(
            decoder,
            hardware_or_software(name.contains("hevc")),
            "{name}"
        );
        same_pictures(name, &hardware, &software);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_videotoolbox_failure_mid_stream_resumes_in_software_from_a_keyframe() {
    for (name, at) in [("tiny-hevc.mp4", 11), ("tiny-h264.mp4", 14)] {
        let path = fixture(name);
        let (software, _) = decode(&path, Decoding::Software);
        let clip = Clip::open(&path).unwrap();
        clip.set_decoding(Decoding::Hardware);
        clip.fail_hardware_at
            .store(at, std::sync::atomic::Ordering::SeqCst);
        let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
        let frames: Vec<(usize, Picture)> = clip
            .run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
                let mut out = Vec::new();
                while let Some(item) = frames.next()? {
                    out.push(item);
                }
                Ok(out)
            })
            .unwrap()
            .into_iter()
            .flatten()
            .collect();
        if super::vt_decode::hardware_decodes(name.contains("hevc")) {
            assert_eq!(clip.decoder(), "videotoolbox and software", "{name}");
            assert!(clip.fell_back(), "{name}");
        } else {
            assert_eq!(clip.decoder(), "software", "{name}");
        }
        same_pictures(name, &frames, &software);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_videotoolbox_session_that_fails_before_its_first_frame_reports_software() {
    for name in ["tiny-hevc.mp4", "tiny-h264.mp4"] {
        let path = fixture(name);
        let (software, _) = decode(&path, Decoding::Software);
        let clip = Clip::open(&path).unwrap();
        clip.set_decoding(Decoding::Hardware);
        clip.fail_hardware_at
            .store(0, std::sync::atomic::Ordering::SeqCst);
        let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
        let frames: Vec<(usize, Picture)> = clip
            .run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
                let mut out = Vec::new();
                while let Some(item) = frames.next()? {
                    out.push(item);
                }
                Ok(out)
            })
            .unwrap()
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(clip.decoder(), "software", "{name}");
        if super::vt_decode::hardware_decodes(name.contains("hevc")) {
            assert!(clip.fell_back(), "{name}");
        }
        same_pictures(name, &frames, &software);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn ten_bit_hevc_decodes_at_full_depth_through_videotoolbox() {
    use serde_json::{Map, Value, json};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main10.mp4");
    let tool = crate::registry::find("video-converter").unwrap().tool;
    let args: Map<String, Value> = json!({
        "input": fixture("tiny-hevc-422.mov"),
        "codec": "hevc",
        "bit_depth": "10",
        "output": path,
    })
    .as_object()
    .cloned()
    .unwrap();
    (tool.run)(&crate::spec::validate(tool.params, args).unwrap()).unwrap();
    assert_eq!(Clip::open(&path).unwrap().profile(), "HEVC Main 10");
    let (software, decoder) = full_depth(&path, Decoding::Software);
    assert_eq!(decoder, "software");
    let (hardware, decoder) = full_depth(&path, Decoding::Hardware);
    assert_eq!(decoder, hardware_or_software(true));
    assert_eq!(hardware.len(), software.len());
    for ((index, image), (other_index, other)) in hardware.iter().zip(&software) {
        assert_eq!(index, other_index);
        let (Image::Wide(picture), Image::Wide(other)) = (image, other) else {
            panic!("frame {index} was not decoded at full depth");
        };
        assert_eq!((picture.depth, other.depth), (10, 10));
        assert_eq!(picture.subsampling, Subsampling::Yuv420);
        assert!(picture.y.iter().any(|sample| sample & 3 != 0));
        assert!(picture.y == other.y, "frame {index} luma differs");
        assert!(picture.u == other.u, "frame {index} Cb differs");
        assert!(picture.v == other.v, "frame {index} Cr differs");
    }
    let (software, _) = decode(&path, Decoding::Software);
    let (hardware, decoder) = decode(&path, Decoding::Hardware);
    assert_eq!(decoder, hardware_or_software(true));
    same_pictures("main10 narrowed", &hardware, &software);
}

#[cfg(target_os = "macos")]
fn two_streams(path: &Path) {
    use super::h264::{annexb_nals, avcc_record, video_trak};
    use super::h264_encoder::{Encoder, EncoderConfig, Preset};
    use super::mp4::{self, GENERATED, Layout, Node, OutTrack, Sample};
    use rusty_h264_common::YuvPlanes;
    let mut data = Vec::new();
    let mut samples = Vec::new();
    let mut first_sets = None;
    for (part, (width, height, qp)) in [(160usize, 96usize, 22u8), (128, 80, 30)]
        .into_iter()
        .enumerate()
    {
        let mut config = EncoderConfig::new(width, height);
        config.gop_size = 8;
        config.min_keyint = 8;
        config.scenecut = 0;
        config.qp = qp;
        config.mbtree = false;
        config.bframes = 0;
        config.preset = Preset::Fast;
        config.framerate = 25.0;
        let mut encoder = Encoder::new(config).unwrap();
        let (mut sps, mut pps) = (Vec::new(), Vec::new());
        for time in 0..16 {
            let y: Vec<u8> = (0..width * height)
                .map(|at| (16 + (at % width + at / width * 2 + time * 5 + part * 40) % 200) as u8)
                .collect();
            let u = vec![(100 + time * 3) as u8; width * height / 4];
            let v = vec![(150 - time * 2) as u8; width * height / 4];
            let planes = YuvPlanes::new(width, height, &y, &u, &v, width, width / 2).unwrap();
            let unit = encoder.encode_planes(&planes).unwrap();
            let mut size = 0u32;
            let mut sync = false;
            let mut keep = |nal: &[u8], data: &mut Vec<u8>| {
                data.extend_from_slice(&(nal.len() as u32).to_be_bytes());
                data.extend_from_slice(nal);
                size += 4 + nal.len() as u32;
            };
            for nal in annexb_nals(&unit) {
                match nal[0] & 0x1f {
                    7 => {
                        sps = nal.to_vec();
                        keep(nal, &mut data);
                    }
                    8 => {
                        pps = nal.to_vec();
                        keep(nal, &mut data);
                    }
                    kind @ (1 | 5) => {
                        sync |= kind == 5;
                        keep(nal, &mut data);
                    }
                    _ => {}
                }
            }
            samples.push(Sample {
                offset: GENERATED,
                size,
                duration: 512,
                cts: 0,
                sync,
            });
        }
        first_sets.get_or_insert((sps, pps));
    }
    let (sps, pps) = first_sets.unwrap();
    let tracks = vec![OutTrack {
        node: video_trak(
            1,
            12_800,
            160,
            96,
            (
                super::out_codec::Codec::H264,
                avcc_record(&sps, &pps).unwrap(),
            ),
            Default::default(),
            false,
        ),
        samples,
        timescale: 12_800,
        pcm_frame: None,
        edits: Vec::new(),
        ctts_signed: false,
    }];
    let layout = Layout {
        ftyp: mp4::ftyp_box(*b"isom", &[b"isom", b"avc1", b"mp41"]),
        moov: Node::parent(*b"moov", vec![super::h264_tests::mvhd(1_000)]),
        timescale: 1_000,
        duration: None,
    };
    mp4::write(&[Path::new("unused")], path, &layout, &tracks, &[&data]).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn videotoolbox_follows_parameter_set_changes_mid_stream() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("switch.mp4");
    two_streams(&path);
    let (software, decoder) = decode(&path, Decoding::Software);
    assert_eq!(decoder, "software");
    assert_eq!(software.len(), 32);
    let (hardware, decoder) = decode(&path, Decoding::Hardware);
    assert_eq!(decoder, hardware_or_software(false));
    same_pictures("parameter switch", &hardware, &software);
}
