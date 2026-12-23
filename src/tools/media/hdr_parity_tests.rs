use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use image::{ImageBuffer, Luma};
use serde_json::{Map, Value, json};

#[cfg(target_os = "macos")]
use super::h264::Signal;
use super::h264::{Clip, Frames};
#[cfg(target_os = "macos")]
use super::parity_support::hex;
use super::parity_support::{check_sums, checked_pictures, expected_pixels, frame_number};
#[cfg(target_os = "macos")]
use super::picture_format::HdrMetadata;
#[cfg(target_os = "macos")]
use super::studio_sdr::StudioSdr;
use super::timeline::{Media, Plan, render_wide};
use super::wide_picture::{Image, Subsampling, WidePicture};
use crate::spec::validate;

const BAR: u16 = 8;
const CLOSE: u16 = 2;
#[cfg(target_os = "macos")]
const GOLDEN_MACHINE_SHA256: &str =
    "63942b0d50b92ae790199c2643c1d0463b54260d7fab2bcdba5c7a3d22d70244";
const UNTONED_FIRST_FRAME: u64 = 0;

type Samples = ImageBuffer<Luma<u16>, Vec<u16>>;

fn fixture(set: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/plan-v2")
        .join(set)
}

fn plan(name: &str, root: &Path, (width, height): (u64, u64), length: u64) -> Value {
    let (source, look) = name.split_once('-').unwrap();
    let mut plan = json!({
        "version": 2,
        "canvas": {
            "width": width, "height": height, "fps": {"num": 30, "den": 1},
            "frames": length, "background": "#000000", "color": "rec709"
        },
        "sources": [{"id": "screen", "path": root.join(format!("{source}.mov")), "kind": "video"}],
        "clips": [{"source": "screen", "start": 0, "end": length, "mute": true}],
    });
    match look {
        "plain" | "resized" | "shrunk" => {}
        "zoom" => {
            plan["zooms"] =
                json!([{"start": 9, "end": 51, "scale": 1.8, "focus": {"x": 0.3, "y": 0.4}}]);
        }
        "cropped" => {
            plan["canvas"]["background"] = json!("#171b25");
            plan["clips"][0]["crop"] = json!({"x": 0.2, "y": 0.1, "width": 0.6, "height": 0.7});
        }
        "grade" => {
            plan["clips"][0]["grade"] =
                json!({"exposure": 0.5, "brightness": 0.05, "contrast": 1.3, "saturation": 1.6});
        }
        "backdrop-cursor" => {
            plan["canvas"]["background"] = json!("#101014");
            plan["backdrop"] = json!({"padding": 10, "radius": 12, "shadow": 40});
            plan["cursor"] = json!({
                "tracks": [{"source": "screen"}], "scale": 1, "smooth": false, "highlight": true
            });
        }
        other => panic!("no plan for the golden case {other}"),
    }
    plan
}

fn render(plan: &Value, output: &Path) -> Value {
    let tool = crate::registry::find("timeline-render").unwrap().tool;
    let args = json!({
        "plan": plan.to_string(),
        "codec": "hevc",
        "bit_depth": "10",
        "quality": "best",
        "output": output,
    });
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map).unwrap())
        .unwrap()
        .data
}

fn composed(plan: &Value, frames: &[u64]) -> BTreeMap<u64, WidePicture> {
    let timeline = Plan::parse(plan).unwrap().resolve().unwrap();
    let media = Media::open(&timeline, Some(frames)).unwrap();
    let mut out = BTreeMap::new();
    render_wide(
        &timeline,
        &media,
        frames,
        (10, Subsampling::Yuv420),
        &mut |frame, picture| {
            out.insert(frame, picture);
            Ok(())
        },
    )
    .unwrap();
    out
}

fn decoded(path: &Path, frames: &[u64]) -> BTreeMap<u64, WidePicture> {
    let clip = Clip::open(path).unwrap();
    let wanted: Vec<usize> = frames.iter().map(|frame| *frame as usize).collect();
    let jobs = clip.sparse_jobs(&wanted).unwrap();
    let pictures = clip
        .run_full_depth(&jobs, 1, &|_, frames: &mut Frames<'_, Image>| {
            let mut out = Vec::new();
            while let Some((index, image)) = frames.next()? {
                out.push((index as u64, image.into_wide(10, Subsampling::Yuv420)));
            }
            Ok(out)
        })
        .unwrap();
    pictures
        .into_iter()
        .flatten()
        .filter(|(index, _)| frames.contains(index))
        .collect()
}

fn stream(path: &Path) -> Value {
    let clip = Clip::open(path).unwrap();
    json!({
        "primaries": clip.signal.primaries,
        "transfer": clip.signal.transfer,
        "matrix": clip.signal.matrix,
        "full_range": clip.signal.full_range,
        "bits": clip.bit_depth(),
        "mastering": clip.hdr_metadata.mastering.is_some(),
        "light": clip.hdr_metadata.light.is_some(),
    })
}

fn expected_stream(facts: &Value) -> Value {
    let code = |key: &str| match facts[key].as_str() {
        Some("ITU_R_709_2") => 1,
        Some("ITU_R_2020") => 9,
        Some("SMPTE_ST_2084_PQ") => 16,
        Some("ITU_R_2100_HLG") => 18,
        other => panic!("unexpected {key} {other:?}"),
    };
    json!({
        "primaries": code("CVImageBufferColorPrimaries"),
        "transfer": code("CVImageBufferTransferFunction"),
        "matrix": code("CVImageBufferYCbCrMatrix"),
        "full_range": facts["FullRangeVideo"] != "0",
        "bits": facts["BitsPerComponent"].as_str().unwrap().parse::<u8>().unwrap(),
        "mastering": !facts["MasteringDisplayColorVolume"].is_null(),
        "light": !facts["ContentLightLevelInfo"].is_null(),
    })
}

#[derive(Default)]
struct Worst {
    luma: (u16, u64, usize, usize),
    chroma: (u16, u64, usize, usize),
    over: usize,
    not_close: usize,
    samples: usize,
}

impl Worst {
    fn max(&self) -> u16 {
        self.luma.0.max(self.chroma.0)
    }

    fn line(&self) -> String {
        format!(
            "luma max {} (f{} {},{}), chroma max {} (f{} {},{}), {:.4}% over {CLOSE}, {} samples over {BAR}",
            self.luma.0,
            self.luma.1,
            self.luma.2,
            self.luma.3,
            self.chroma.0,
            self.chroma.1,
            self.chroma.2,
            self.chroma.3,
            100.0 * self.not_close as f64 / self.samples.max(1) as f64,
            self.over
        )
    }
}

fn compare(frame: u64, ours: &WidePicture, golden: &Samples, worst: &mut Worst) {
    let (width, height) = (ours.width, ours.height);
    let half = width / 2;
    let mut check = |ours: u16, x: usize, y: usize, luma: bool| {
        let delta = ours.abs_diff(golden.get_pixel(x as u32, y as u32)[0]);
        let slot = if luma {
            &mut worst.luma
        } else {
            &mut worst.chroma
        };
        if delta > slot.0 {
            *slot = (delta, frame, x, y);
        }
        worst.over += usize::from(delta > BAR);
        worst.not_close += usize::from(delta > CLOSE);
        worst.samples += 1;
    };
    for y in 0..height {
        for x in 0..width {
            check(ours.y[y * width + x], x, y, true);
        }
    }
    for y in 0..height / 2 {
        for x in 0..half {
            check(ours.u[y * half + x], x, height + y, false);
            check(ours.v[y * half + x], half + x, height + y, false);
        }
    }
}

#[cfg(target_os = "macos")]
fn reference() -> WidePicture {
    let (width, height) = (64usize, 32usize);
    let (chroma_width, chroma_height) = (width / 2, height / 2);
    let plane = |width: usize, height: usize, across: usize, down: usize| {
        (0..height)
            .flat_map(|row| {
                (0..width).map(move |column| (64 + (column * across + row * down) % 877) as u16)
            })
            .collect::<Vec<u16>>()
    };
    WidePicture::new(
        (width, height),
        10,
        Subsampling::Yuv420,
        [
            plane(width, height, 13, 29),
            plane(chroma_width, chroma_height, 31, 7),
            plane(chroma_width, chroma_height, 5, 53),
        ],
    )
    .unwrap()
}

#[cfg(target_os = "macos")]
fn converts_like_the_golden_machine() -> bool {
    let mut bytes = Vec::new();
    for transfer in [16, 18] {
        let signal = Signal {
            primaries: 9,
            transfer,
            matrix: 9,
            full_range: false,
        };
        let mapped = StudioSdr::open(signal, HdrMetadata::default())
            .and_then(|studio| studio.convert(&reference()).unwrap());
        let Some(mapped) = mapped else {
            println!(
                "this run does not gate: videotoolbox is unavailable on this machine, so the portable tone map ran"
            );
            return false;
        };
        for sample in [&mapped.y, &mapped.u, &mapped.v].into_iter().flatten() {
            bytes.extend(sample.to_le_bytes());
        }
    }
    let digest = hex(&bytes);
    if digest == GOLDEN_MACHINE_SHA256 {
        println!("this run gates: videotoolbox on this machine maps HDR like the golden machine");
        return true;
    }
    println!(
        "this run does not gate: videotoolbox on this machine maps HDR differently from the golden machine (sha {digest})"
    );
    false
}

#[cfg(not(target_os = "macos"))]
fn converts_like_the_golden_machine() -> bool {
    println!(
        "this run does not gate: off macOS HDR video takes the portable tone map, not VideoToolbox's"
    );
    false
}

#[test]
fn timeline_render_maps_hdr_like_studio() {
    check_set(
        "hdr",
        "KIMOYO_HDR_GOLDENS",
        &[
            "pq.mov",
            "pq.mov.cursor.json",
            "hlg.mov",
            "hlg.mov.cursor.json",
        ],
    );
}

#[test]
fn timeline_render_zooms_resizes_and_crops_hdr_like_studio() {
    check_set(
        "hdr-geometry",
        "KIMOYO_HDR_GEOMETRY_GOLDENS",
        &["pq.mov", "hlg.mov"],
    );
}

#[test]
fn timeline_render_shrinks_hdr_to_a_third_like_studio() {
    check_set(
        "hdr-shrink",
        "KIMOYO_HDR_SHRINK_GOLDENS",
        &["pq.mov", "hlg.mov"],
    );
}

fn check_set(set: &str, variable: &str, sources: &[&str]) {
    let frozen = std::env::var_os(variable).map(PathBuf::from);
    let fixture = fixture(set);
    if frozen.is_none() && !fixture.is_dir() {
        println!(
            "skipped: {} is not here, as in a published crate",
            fixture.display()
        );
        return;
    }
    let gated = converts_like_the_golden_machine();
    check_sums(&fixture);
    let expected = expected_pixels(&fixture);
    let root = frozen.clone().unwrap_or_else(|| fixture.clone());
    for source in sources {
        assert_eq!(
            std::fs::read(root.join(source)).unwrap(),
            std::fs::read(fixture.join(source)).unwrap(),
            "{source} differs from the committed fixture"
        );
    }
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("manifest.json")).unwrap())
            .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for golden in manifest["goldens"].as_array().unwrap() {
        let name = golden["name"].as_str().unwrap();
        let side = |key: &str| golden[key].as_u64().or(manifest[key].as_u64()).unwrap();
        let length = golden["stream"]["frames"].as_u64().unwrap();
        let plan = plan(name, &root, (side("width"), side("height")), length);
        let mut sets = Vec::new();
        for (key, folder) in [("composed", "composed/"), ("samples", "")] {
            let names: Vec<String> = golden[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|frame| format!("{name}/{folder}frame-{:06}.png", frame.as_u64().unwrap()))
                .filter(|path| frozen.is_some() || expected.contains_key(path))
                .collect();
            let pictures = checked_pictures(&root, &names, &expected);
            let frames: BTreeMap<u64, Samples> = pictures
                .iter()
                .map(|(path, image)| {
                    let file = path.rsplit_once('/').unwrap().1;
                    (frame_number(file).unwrap(), image.to_luma16())
                })
                .collect();
            sets.push((key, frames));
        }
        let output = cfg!(target_os = "macos").then(|| {
            let output = folder.path().join(format!("{name}.mp4"));
            let facts = render(&plan, &output);
            assert_eq!(facts["video_codec"], "HEVC Main 10", "{name} codec");
            assert_eq!(
                stream(&output),
                expected_stream(&golden["stream"]),
                "{name} stream tags"
            );
            output
        });
        for (key, frames) in &sets {
            let numbers: Vec<u64> = frames.keys().copied().collect();
            let ours = match (*key, &output) {
                (_, _) if numbers.is_empty() => continue,
                ("composed", _) => composed(&plan, &numbers),
                (_, Some(output)) => decoded(output, &numbers),
                (_, None) => continue,
            };
            let (mut toned, mut first) = (Worst::default(), Worst::default());
            for (frame, golden) in frames {
                let worst = if *frame == UNTONED_FIRST_FRAME {
                    &mut first
                } else {
                    &mut toned
                };
                compare(*frame, &ours[frame], golden, worst);
            }
            println!("{name} {key}: {}", toned.line());
            if frames.contains_key(&UNTONED_FIRST_FRAME) {
                println!(
                    "{name} {key} frame {UNTONED_FIRST_FRAME}: {}, not gated: Studio leaves the first HDR frame untoned",
                    first.line()
                );
            }
            if gated && *key == "composed" && toned.max() > BAR {
                failures.push(format!(
                    "{name} composed max {}/1023, allowed {BAR}",
                    toned.max()
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
