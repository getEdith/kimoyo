use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use image::RgbImage;
use serde_json::{Value, json};

use super::camera_layer::studio_rect;
use super::linear::Output;
use super::parity_support::{Goldens, goldens, render};

const FROZEN: &str = "KIMOYO_SOURCE_MATRIX_GOLDENS";
const LIMIT: u8 = 2;
const CANVAS: (u32, u32) = (640, 360);
const CAMERA: [u32; 4] = [313, 173, 320, 180];
const OVERLAY: [u32; 4] = [242, 153, 156, 53];
const WHITE: usize = 6;

const PAL: [[u8; 3]; 24] = [
    [255, 0, 0],
    [0, 255, 27],
    [0, 0, 254],
    [0, 255, 255],
    [255, 0, 253],
    [255, 255, 27],
    [255, 255, 255],
    [0, 0, 0],
    [196, 51, 51],
    [34, 192, 55],
    [52, 51, 192],
    [38, 179, 179],
    [182, 51, 177],
    [192, 192, 54],
    [127, 127, 127],
    [64, 64, 64],
    [232, 178, 148],
    [196, 140, 111],
    [117, 74, 52],
    [73, 128, 203],
    [100, 140, 65],
    [233, 128, 29],
    [90, 51, 127],
    [242, 230, 205],
];
const SMPTE_C: [[u8; 3]; 24] = [
    [246, 33, 0],
    [56, 251, 0],
    [25, 31, 255],
    [61, 253, 255],
    [248, 46, 255],
    [253, 253, 0],
    [255, 255, 255],
    [0, 0, 0],
    [187, 56, 50],
    [65, 189, 50],
    [55, 56, 193],
    [66, 177, 179],
    [174, 60, 179],
    [191, 190, 49],
    [127, 127, 127],
    [64, 64, 64],
    [227, 178, 147],
    [191, 140, 110],
    [114, 74, 51],
    [82, 129, 204],
    [104, 138, 63],
    [224, 129, 23],
    [88, 54, 128],
    [241, 230, 204],
];
const BT709: [[u8; 3]; 24] = [
    [255, 24, 0],
    [0, 216, 0],
    [0, 15, 255],
    [0, 231, 255],
    [255, 39, 255],
    [255, 240, 0],
    [255, 255, 255],
    [0, 0, 0],
    [204, 65, 49],
    [41, 170, 47],
    [50, 60, 199],
    [40, 167, 181],
    [188, 71, 182],
    [194, 184, 45],
    [127, 127, 127],
    [64, 64, 64],
    [235, 181, 145],
    [199, 143, 108],
    [120, 77, 50],
    [71, 127, 208],
    [100, 132, 61],
    [240, 132, 20],
    [91, 59, 130],
    [243, 230, 203],
];
const SMPTE_C_IN_P3: [[u8; 3]; 24] = [
    [228, 62, 36],
    [127, 248, 75],
    [28, 34, 245],
    [130, 250, 253],
    [229, 72, 247],
    [253, 253, 84],
    [255, 255, 255],
    [0, 0, 0],
    [180, 74, 64],
    [110, 194, 79],
    [63, 64, 193],
    [107, 184, 186],
    [170, 76, 182],
    [198, 198, 83],
    [138, 138, 138],
    [73, 73, 73],
    [223, 188, 162],
    [191, 153, 125],
    [119, 86, 63],
    [103, 139, 205],
    [122, 148, 81],
    [216, 145, 57],
    [93, 63, 135],
    [241, 233, 213],
];

type Patches = [[u8; 3]; 24];

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan-v2/source-matrix")
}

fn size_of(source: &str) -> (u32, u32) {
    let (size, _) = source.split_once('-').unwrap();
    let (width, height) = size.split_once('x').unwrap();
    (width.parse().unwrap(), height.parse().unwrap())
}

fn correct_colors(source: &str) -> Option<&'static Patches> {
    let (width, height) = size_of(source);
    match source.split_once('-').unwrap().1 {
        "bt601-pal" => Some(&PAL),
        "bt601-smpte" => Some(&SMPTE_C),
        "untagged" if width <= 704 && height <= 576 => Some(&SMPTE_C),
        _ => None,
    }
}

fn plan(root: &Path, sources: &[&str]) -> Value {
    let length = 60 / sources.len();
    let clips: Vec<Value> = (0..sources.len())
        .map(|index| {
            json!({
                "source": index.to_string(), "start": index * length,
                "end": (index + 1) * length, "in": 0
            })
        })
        .collect();
    let mut listed: Vec<Value> = sources
        .iter()
        .enumerate()
        .map(|(index, source)| {
            json!({
                "id": index.to_string(), "path": root.join(format!("{source}.mov")),
                "kind": "video"
            })
        })
        .collect();
    listed.push(json!({"id": "overlay", "path": root.join("overlay.png"), "kind": "image"}));
    json!({
        "version": 2,
        "canvas": {
            "width": CANVAS.0, "height": CANVAS.1, "fps": {"num": 30, "den": 1}, "frames": 60,
            "background": "#171b25"
        },
        "sources": listed,
        "clips": clips
    })
}

fn case_plan(root: &Path, name: &str) -> (Value, Vec<String>) {
    let sources: Vec<String> = if let Some(clip) = name.strip_prefix("clip-") {
        vec![clip.to_owned()]
    } else if let Some(label) = name.strip_prefix("p3-canvas-") {
        vec![format!("640x360-{label}")]
    } else if let Some(label) = name.strip_prefix("picture-over-") {
        vec![format!("640x360-{label}")]
    } else if let Some((_, screen)) = name.split_once("-over-") {
        vec![format!("640x360-{screen}")]
    } else {
        let (_, clips) = name.strip_prefix("cut-").unwrap().split_once('-').unwrap();
        let (first, second) = clips.split_once("-to-").unwrap();
        vec![first.to_owned(), second.to_owned()]
    };
    let names: Vec<&str> = sources.iter().map(String::as_str).collect();
    let mut plan = plan(root, &names);
    if name.starts_with("p3-") {
        plan["canvas"]["color"] = json!("display-p3");
    }
    if name.starts_with("picture-") {
        plan["annotations"] = json!([{
            "start": 0, "end": 60, "position": {"x": 50, "y": 50},
            "size": {"width": 25, "height": 16}, "image": {"source": "overlay"}
        }]);
    }
    if let Some(camera) = name.strip_prefix("camera-") {
        let (label, _) = camera.split_once("-over-").unwrap();
        let rect = studio_rect((640.0, 360.0), (640.0, 360.0), 50.0, (0.84, 0.8), 2.0);
        plan["sources"].as_array_mut().unwrap().push(json!({
            "id": "camera", "path": root.join(format!("640x360-{label}.mov")), "kind": "video"
        }));
        plan["camera"] = json!({"feeds": [{
            "source": "camera", "follows": "0", "offset": 0,
            "rect": {"x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height}
        }]});
    }
    if let Some(kind) = name
        .strip_prefix("cut-")
        .and_then(|cut| cut.split('-').next())
        && kind != "none"
    {
        plan["transitions"] = json!([{"at": 30, "kind": kind, "duration": 0.6}]);
    }
    (plan, sources)
}

fn fitted((width, height): (u32, u32)) -> [u32; 4] {
    let scale =
        (f64::from(CANVAS.0) / f64::from(width)).min(f64::from(CANVAS.1) / f64::from(height));
    let drawn = (
        (f64::from(width) * scale).round() as u32,
        (f64::from(height) * scale).round() as u32,
    );
    [
        (CANVAS.0 - drawn.0) / 2,
        (CANVAS.1 - drawn.1) / 2,
        drawn.0,
        drawn.1,
    ]
}

fn patches(image: &RgbImage, [left, top, width, height]: [u32; 4]) -> Patches {
    std::array::from_fn(|index| {
        let (column, row) = (index as u32 % 8, index as u32 / 8);
        image
            .get_pixel(
                left + (2 * column + 1) * width / 16,
                top + (2 * row + 1) * height / 6,
            )
            .0
    })
}

fn distance(ours: &Patches, wanted: &Patches, hidden: impl Fn(usize) -> bool) -> u8 {
    ours.iter()
        .zip(wanted)
        .enumerate()
        .filter(|(index, _)| !hidden(*index))
        .flat_map(|(_, (ours, wanted))| ours.iter().zip(wanted))
        .map(|(ours, wanted)| ours.abs_diff(*wanted))
        .max()
        .unwrap()
}

fn covered(name: &str, index: usize) -> bool {
    let (column, row) = (index % 8, index / 8);
    if name.starts_with("camera-") {
        column >= 4 && row >= 1
    } else {
        name.starts_with("picture-") && (3..=4).contains(&column) && row == 1
    }
}

fn faded(colors: &Patches, white: u8) -> Patches {
    let linear = |value: u8| Output::Rec709.to_linear(f32::from(value) / 255.0);
    colors.map(|color| {
        color.map(|value| {
            (Output::Rec709.encode(linear(value) * linear(white)) * 255.0).round() as u8
        })
    })
}

fn with_headroom(wanted: Patches, full: &Patches, recorded: &Patches) -> Patches {
    std::array::from_fn(|index| {
        std::array::from_fn(|channel| {
            let value = wanted[index][channel];
            if full[index][channel] == u8::MAX {
                value.max(recorded[index][channel])
            } else {
                value
            }
        })
    })
}

struct Rendered {
    name: String,
    frame: u64,
    source: String,
    ours: RgbImage,
    studio: RgbImage,
}

fn rendered(goldens: &Goldens, wanted: impl Fn(&str) -> bool) -> Vec<Rendered> {
    let folder = tempfile::tempdir().unwrap();
    let mut out = Vec::new();
    for (name, frames) in goldens.cases.iter().filter(|(name, _)| wanted(name)) {
        let (plan, sources) = case_plan(&goldens.root, name);
        let numbers: Vec<u64> = frames.iter().map(|(frame, _)| *frame).collect();
        let target = folder.path().join(name);
        render(&plan, &numbers, &target);
        for (frame, studio) in frames {
            let side = usize::from(sources.len() == 2 && *frame >= 30);
            let ours = image::open(target.join(format!("frame-{frame:06}.png"))).unwrap();
            out.push(Rendered {
                name: name.clone(),
                frame: *frame,
                source: sources[side].clone(),
                ours: ours.to_rgb8(),
                studio: studio.clone(),
            });
        }
    }
    assert!(!out.is_empty());
    out
}

fn all_within(distances: &BTreeMap<String, u8>) {
    println!("{distances:#?}");
    let failures: Vec<_> = distances
        .iter()
        .filter(|(_, worst)| **worst > LIMIT)
        .collect();
    assert!(failures.is_empty(), "over {LIMIT}: {failures:?}");
}

fn recorded() -> Option<Goldens> {
    goldens(&fixture(), FROZEN, &["overlay.png"])
}

#[test]
fn clips_keep_the_right_colors_whatever_their_label() {
    let Some(goldens) = recorded() else {
        return;
    };
    let mut distances = BTreeMap::new();
    for case in rendered(&goldens, |name| !name.starts_with("p3-")) {
        let blurred = case.name.starts_with("cut-blur") && (22..38).contains(&case.frame);
        if blurred && correct_colors(&case.source).is_some() {
            continue;
        }
        let at = fitted(size_of(&case.source));
        let studio = patches(&case.studio, at);
        let wanted = match correct_colors(&case.source) {
            Some(correct) => {
                let worst = distance(
                    &studio,
                    &with_headroom(faded(&BT709, studio[WHITE][0]), &BT709, &studio),
                    |index| covered(&case.name, index),
                );
                assert!(worst <= LIMIT, "{} was recorded differently", case.name);
                faded(correct, studio[WHITE][0])
            }
            None => studio,
        };
        let worst = distance(&patches(&case.ours, at), &wanted, |index| {
            covered(&case.name, index)
        });
        distances.insert(format!("{} f{}", case.name, case.frame), worst);
    }
    all_within(&distances);
}

#[test]
fn the_camera_layer_has_studios_colors_whatever_its_label() {
    let Some(goldens) = recorded() else {
        return;
    };
    let distances = rendered(&goldens, |name| name.starts_with("camera-"))
        .into_iter()
        .map(|case| {
            let worst = distance(
                &patches(&case.ours, CAMERA),
                &patches(&case.studio, CAMERA),
                |_| false,
            );
            (case.name, worst)
        })
        .collect();
    all_within(&distances);
}

#[test]
fn clips_match_studios_camera_layer() {
    let Some(goldens) = recorded() else {
        return;
    };
    let labels = ["bt601-smpte", "bt601-pal", "bt601-matrix-only", "untagged"];
    let distances = rendered(&goldens, |name| {
        labels
            .iter()
            .any(|label| name == format!("clip-640x360-{label}"))
    })
    .into_iter()
    .map(|case| {
        let label = case.source.strip_prefix("640x360-").unwrap();
        let camera = &goldens.cases[&format!("camera-{label}-over-bt709")][0].1;
        let ours = patches(&case.ours, fitted(CANVAS));
        (
            case.name,
            distance(&ours, &patches(camera, CAMERA), |_| false),
        )
    })
    .collect();
    all_within(&distances);
}

#[test]
fn a_picture_on_top_does_not_change_with_the_label_below() {
    let Some(goldens) = recorded() else {
        return;
    };
    let [left, top, width, height] = OVERLAY;
    let cases = rendered(&goldens, |name| name.starts_with("picture-"));
    let seen: Vec<RgbImage> = cases
        .iter()
        .map(|case| image::imageops::crop_imm(&case.ours, left, top, width, height).to_image())
        .collect();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0], seen[1]);
    for case in &cases {
        let studio = image::imageops::crop_imm(&case.studio, left, top, width, height).to_image();
        let worst = seen[0]
            .as_raw()
            .iter()
            .zip(studio.as_raw())
            .map(|(ours, studio)| ours.abs_diff(*studio))
            .max()
            .unwrap();
        assert!(worst <= LIMIT, "{} differs by {worst}", case.name);
    }
}

#[test]
fn a_display_p3_timeline_keeps_the_right_colors_too() {
    let Some(goldens) = recorded() else {
        return;
    };
    let distances = rendered(&goldens, |name| name.starts_with("p3-"))
        .into_iter()
        .map(|case| {
            let ours = patches(&case.ours, fitted(CANVAS));
            (case.name, distance(&ours, &SMPTE_C_IN_P3, |_| false))
        })
        .collect();
    all_within(&distances);
}
