use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::output::Output;
use crate::spec::{ErrorKind, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = crate::registry::find(name).unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn invalid_message(name: &str, args: Value) -> String {
    let error = run(name, args).unwrap_err();
    assert_eq!(ErrorKind::of(&error), ErrorKind::Invalid, "{error:#}");
    format!("{error:#}")
}

fn clip_in(dir: &Path) -> PathBuf {
    let path = dir.join("clip.mp4");
    super::h264_fixture(&path);
    path
}

#[test]
fn prores_is_written_to_mov_only() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    let target = dir.path().join("out.mp4");
    let message = invalid_message(
        "video-converter",
        json!({ "input": input, "codec": "prores", "output": target }),
    );
    assert!(
        message.contains("ProRes") && message.contains(".mov"),
        "{message}"
    );
    assert!(!target.exists());
    let message = invalid_message(
        "video-converter",
        json!({ "input": input, "codec": "hevc", "format": "mkv" }),
    );
    assert!(message.contains("HEVC"), "{message}");
    let message = invalid_message(
        "video-converter",
        json!({ "input": input, "codec": "hevc", "prores_profile": "422" }),
    );
    assert!(message.contains("prores_profile"), "{message}");
    let message = invalid_message(
        "video-converter",
        json!({ "input": input, "codec": "hevc", "format": "gif" }),
    );
    assert!(message.contains("hevc"), "{message}");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn hevc_and_prores_are_refused_off_macos() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    for (tool, codec, name, file) in [
        ("video-converter", "hevc", "HEVC", "hevc.mp4"),
        ("video-converter", "prores", "ProRes 422 HQ", "prores.mov"),
        ("video-compress", "hevc", "HEVC", "small.mp4"),
    ] {
        let target = dir.path().join(file);
        let message = invalid_message(
            tool,
            json!({ "input": input, "codec": codec, "output": target }),
        );
        assert!(message.contains(name), "{message}");
        assert!(message.contains("macOS"), "{message}");
        assert!(message.contains(std::env::consts::OS), "{message}");
        assert!(!target.exists(), "{file}");
    }
}

#[cfg(target_os = "macos")]
fn decoded_frames(path: &Path) -> Vec<super::h264::Picture> {
    use super::h264::{Clip, Frames};
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            out.push(picture);
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(target_os = "macos")]
fn luma_psnr(a: &super::h264::Picture, b: &super::h264::Picture) -> f64 {
    let mse =
        a.y.iter()
            .zip(&b.y)
            .map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2))
            .sum::<f64>()
            / a.y.len() as f64;
    10.0 * (255.0 * 255.0 / mse.max(1e-9)).log10()
}

#[cfg(target_os = "macos")]
fn inspect(path: &Path) -> Value {
    run("video-inspector", json!({ "input": path }))
        .unwrap()
        .data
}

#[cfg(target_os = "macos")]
fn sample_entry(path: &Path) -> [u8; 4] {
    super::mp4::read(path)
        .unwrap()
        .tracks
        .iter()
        .find(|track| track.is_video())
        .unwrap()
        .codec
}

#[cfg(target_os = "macos")]
#[test]
fn hevc_encodes_through_videotoolbox_and_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    let source = decoded_frames(&input);
    let mp4 = dir.path().join("hevc.mp4");
    let mov = dir.path().join("hevc.mov");
    let converted = run(
        "video-converter",
        json!({ "input": input, "codec": "hevc", "output": mp4 }),
    )
    .unwrap()
    .data;
    let compressed = run(
        "video-compress",
        json!({ "input": input, "codec": "hevc", "output": mov }),
    )
    .unwrap()
    .data;
    for (path, data) in [(&mp4, &converted), (&mov, &compressed)] {
        assert_eq!(data["video_codec"], "HEVC Main", "{data}");
        assert_eq!(data["video_encoder"], "videotoolbox", "{data}");
        assert_eq!(data["frames"], 64, "{data}");
        assert_eq!(sample_entry(path), *b"hvc1");
        let clip = super::h264::Clip::open(path).unwrap();
        assert_eq!((clip.width, clip.height), (192, 108));
        assert_eq!(clip.profile(), "HEVC Main");
        assert_eq!(clip.order.len(), 64);
        let frames = decoded_frames(path);
        assert_eq!(frames.len(), 64);
        for (position, (picture, expected)) in frames.iter().zip(&source).enumerate() {
            let quality = luma_psnr(picture, expected);
            assert!(quality > 30.0, "frame {position}: {quality:.1} dB");
        }
        let report = inspect(path);
        let video = &report["tracks"][0];
        assert_eq!(video["type"], "video", "{report}");
        assert_eq!(video["codec"], "hvc1", "{report}");
        assert!(
            video["codec_name"].as_str().unwrap().contains("HEVC"),
            "{report}"
        );
        assert_eq!(video["width"], 192, "{report}");
        assert_eq!(video["height"], 108, "{report}");
        assert_eq!(video["bit_depth"], 8, "{report}");
        assert_eq!(video["pixel_format"], "yuv420p", "{report}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn prores_encodes_into_mov_through_videotoolbox_and_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path());
    let source = decoded_frames(&input);
    for (profile, fourcc, name, file) in [
        (None, *b"apch", "ProRes 422 HQ", "hq"),
        (Some("422"), *b"apcn", "ProRes 422", "standard"),
        (Some("4444"), *b"ap4h", "ProRes 4444", "full"),
    ] {
        let mut args =
            json!({ "input": input, "codec": "prores", "output": dir.path().join(file).join("") });
        if let Some(profile) = profile {
            args["prores_profile"] = json!(profile);
        }
        let output = run("video-converter", args).unwrap();
        let path = &output.files[0];
        assert_eq!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("mov"),
            "{name}"
        );
        assert_eq!(output.data["video_codec"], name);
        assert_eq!(output.data["container"], "mov");
        assert_eq!(output.data["frames"], 64);
        assert_eq!(sample_entry(path), fourcc, "{name}");
        let clip = super::h264::Clip::open(path).unwrap();
        assert_eq!((clip.width, clip.height), (192, 108), "{name}");
        assert_eq!(clip.profile(), name);
        let frames = decoded_frames(path);
        assert_eq!(frames.len(), 64, "{name}");
        for (position, (picture, expected)) in frames.iter().zip(&source).enumerate() {
            let quality = luma_psnr(picture, expected);
            assert!(quality > 35.0, "{name} frame {position}: {quality:.1} dB");
        }
        let report = inspect(path);
        let video = &report["tracks"][0];
        assert_eq!(
            video["codec"],
            std::str::from_utf8(&fourcc).unwrap(),
            "{report}"
        );
        assert!(
            video["codec_name"].as_str().unwrap().contains("ProRes"),
            "{report}"
        );
        assert_eq!(video["color_primaries"], "bt709", "{report}");
        assert_eq!(video["color_matrix"], "bt709", "{report}");
        assert_eq!(video["width"], 192, "{report}");
        assert_eq!(video["height"], 108, "{report}");
    }
}
