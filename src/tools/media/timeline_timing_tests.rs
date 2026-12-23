use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::decode::Source;
use super::timeline::Plan;
use crate::spec::validate;

const LEVEL_DB: f64 = 0.1;
const QUIET: f64 = 0.02;
const READABLE: f64 = 0.1;
const SILENT: f64 = 1e-4;
const NEAR: usize = 300;
const ATTACK: usize = 48;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/plan-v2/sound-timing")
        .join(name)
}

fn table(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(fixture(name)).unwrap()).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

fn index(value: &Value) -> usize {
    value.as_u64().unwrap() as usize
}

fn ramp(path: &Path, rate: u32, samples: usize, right: f32) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for sample in 0..samples {
        writer
            .write_sample((0.9 * sample as f64 / samples as f64) as f32)
            .unwrap();
        writer.write_sample(right).unwrap();
    }
    writer.finalize().unwrap();
}

fn render(plan: &Value, options: &Value, output: &Path) {
    let mut args: Map<String, Value> = options.as_object().cloned().unwrap();
    args.insert("plan".to_owned(), Value::String(plan.to_string()));
    args.insert("output".to_owned(), json!(output));
    let tool = crate::registry::find("timeline-render").unwrap().tool;
    (tool.run)(&validate(tool.params, args).unwrap()).unwrap();
}

struct Heard {
    left: Vec<f64>,
    right: Vec<f64>,
}

impl Heard {
    fn read(path: &Path) -> Self {
        let mut source = Source::open(path).unwrap();
        assert_eq!(source.channels, 2);
        let mut heard = Self {
            left: Vec::new(),
            right: Vec::new(),
        };
        while let Some(block) = source.next_block().unwrap() {
            for frame in block.as_chunks::<2>().0 {
                heard.left.push(f64::from(frame[0]));
                heard.right.push(f64::from(frame[1]));
            }
        }
        heard
    }

    fn first(&self) -> usize {
        onset(self.right.iter().copied())
    }

    fn end(&self) -> usize {
        self.right.len() - onset(self.right.iter().rev().copied())
    }

    fn wraps(&self) -> Vec<usize> {
        let share = |at: usize| self.left[at] / self.right[at];
        let drops: Vec<usize> = (self.first() + 1..self.end())
            .filter(|&at| {
                self.right[at].abs() > QUIET
                    && self.right[at - 1].abs() > QUIET
                    && share(at) < share(at - 1) - 0.5
            })
            .collect();
        drops
            .iter()
            .enumerate()
            .filter(|(index, at)| drops.get(index + 1).is_none_or(|next| *next > *at + 4))
            .map(|(_, at)| *at)
            .collect()
    }
}

fn onset(levels: impl Iterator<Item = f64>) -> usize {
    let levels: Vec<f64> = levels.map(f64::abs).collect();
    (0..levels.len())
        .find(|&at| {
            let after = &levels[at..levels.len().min(at + ATTACK)];
            levels[at] > SILENT && levels[at] >= after.iter().copied().fold(0.0, f64::max) * 0.5
        })
        .unwrap()
}

struct Allowed {
    start: f64,
    end: f64,
    position: f64,
    wrap: Option<f64>,
    edges: Vec<usize>,
}

fn drawn(track: &Value, time: f64) -> f64 {
    let points = list(&track["volume"]);
    let at = |point: &Value| (number(&point["timeSec"]), number(&point["level"]));
    for pair in points.windows(2) {
        let ((from, before), (to, after)) = (at(&pair[0]), at(&pair[1]));
        if (from..to).contains(&time) {
            return before + (after - before) * (time - from) / (to - from);
        }
    }
    points.last().map(|point| at(point).1).unwrap()
}

fn compare(
    label: &str,
    golden: &Value,
    heard: &Heard,
    stride: usize,
    allowed: &Allowed,
    expected: impl Fn(usize, f64) -> Option<(f64, f64)>,
) -> Vec<String> {
    let studio = &golden["studio"];
    let mut problems = Vec::new();
    let (first, end) = (index(&studio["first"]), index(&studio["end"]));
    let late = heard.first() as f64 - first as f64;
    if late.abs() > allowed.start {
        problems.push(format!(
            "{label}: starts {late} samples from Studio's start"
        ));
    }
    let longer = heard.end() as f64 - end as f64;
    if longer.abs() > allowed.end {
        problems.push(format!("{label}: ends {longer} samples from Studio's end"));
    }
    let wraps = heard.wraps();
    let known: Vec<usize> = list(&studio["wraps"]).iter().map(index).collect();
    if let Some(most) = allowed.wrap
        && (wraps.len() != known.len()
            || wraps
                .iter()
                .zip(&known)
                .any(|(ours, theirs)| ours.abs_diff(*theirs) as f64 > most))
    {
        problems.push(format!("{label}: wraps at {wraps:?}, Studio at {known:?}"));
    }
    let pairs = list(&studio["left"]).iter().zip(list(&studio["right"]));
    let (mut level_off, mut position_off) = (0.0f64, 0.0f64);
    let mut compared = 0;
    for (step, (left, right)) in pairs.enumerate() {
        let at = step * stride;
        if at >= heard.right.len()
            || [first, end]
                .iter()
                .chain(&known)
                .chain(&allowed.edges)
                .any(|edge| at.abs_diff(*edge) < NEAR)
        {
            continue;
        }
        let Some((level, scale)) = expected(at, number(right)) else {
            continue;
        };
        compared += 1;
        let ours = (heard.left[at], heard.right[at]);
        if level.abs() < QUIET {
            if (ours.1 - level).abs() > QUIET * 0.012 {
                problems.push(format!("{label}: {} at {at}, expected {level}", ours.1));
            }
            continue;
        }
        level_off = level_off.max((20.0 * (ours.1 / level).log10()).abs());
        if level.abs() > READABLE {
            let studio = number(left) / number(right);
            position_off = position_off.max((ours.0 / ours.1 - studio).abs() * scale);
        }
    }
    println!(
        "{label}: start {late:+}, end {longer:+}, wraps {wraps:?} for {known:?}, level {level_off:.4} dB, position {position_off:.2} samples, {compared} points"
    );
    if compared < 20 {
        problems.push(format!("{label}: only {compared} points compared"));
    }
    if level_off > LEVEL_DB {
        problems.push(format!("{label}: level {level_off:.3} dB off"));
    }
    if position_off > allowed.position {
        problems.push(format!("{label}: {position_off:.2} source samples off"));
    }
    problems
}

#[test]
fn tracks_follow_studio_between_frames_and_through_curves_and_loops() {
    let folder = tempfile::tempdir().unwrap();
    let table = table("tracks.json");
    for source in list(&table["sources"]) {
        let name = source["file"].as_str().unwrap();
        let path = folder.path().join(name);
        if name == "short-aac.m4a" {
            std::fs::copy(fixture(name), path).unwrap();
        } else {
            let rate = index(&source["sample_rate"]) as u32;
            ramp(&path, rate, index(&source["samples"]), 0.5);
        }
    }
    let mut problems = Vec::new();
    for golden in list(&table["goldens"]) {
        let name = golden["name"].as_str().unwrap();
        let (track, settings) = (&golden["track"], &golden["settings"]);
        let rate = number(&settings["sample_rate"]);
        let source = list(&table["sources"])
            .iter()
            .find(|source| source["file"] == golden["source"])
            .unwrap();
        let start = number(&track["start_seconds"]);
        let volume: Vec<Value> = list(&track["volume"])
            .iter()
            .map(|point| json!({ "time": point["timeSec"], "level": point["level"] }))
            .collect();
        let plan = json!({
            "version": 2,
            "canvas": { "width": 64, "height": 36, "fps": { "num": 30, "den": 1 }, "frames": 90 },
            "sources": [{ "id": "a", "path": folder.path().join(golden["source"].as_str().unwrap()), "kind": "audio" }],
            "audio": [{
                "source": "a",
                "start": start * 30.0,
                "in": track["offset_seconds"],
                "duration": number(&track["end_seconds"]) - start,
                "gain_db": track["gain_db"],
                "speed": track["speed"],
                "loop": track["loop"],
                "volume": volume,
            }],
        });
        let output = folder.path().join(format!("out-{name}.wav"));
        let options = json!({
            "mode": "audio",
            "sample_rate": settings["sample_rate"].to_string(),
            "start_frame": settings["start_frame"],
            "end_frame": settings["end_frame"],
        });
        render(&plan, &options, &output);
        let heard = Heard::read(&output);
        assert_eq!(
            heard.right.len(),
            index(&golden["studio"]["frames"]),
            "{name}"
        );
        let own = number(&source["sample_rate"]);
        let resampled = (own - rate).abs() > 0.5;
        let blurred = 0.0004 * rate;
        let mut allowed = Allowed {
            start: if resampled { blurred } else { 1.0 },
            end: if resampled { blurred } else { 1.0 },
            position: (own / rate).max(1.0),
            wrap: Some((rate / own).ceil()),
            edges: Vec::new(),
        };
        match name {
            "start-44k" => {
                (allowed.start, allowed.end, allowed.position) = (19.0, blurred + 18.0, 17.0);
            }
            "start-44100" => allowed.position = 6.6,
            "loop-44k" | "loop-44100" => allowed.position += 0.5,
            "fades" | "loop-fades" | "curve-past-end" => (allowed.start, allowed.end) = (3.0, 3.0),
            "curve-step" => allowed.edges = vec![48_000],
            _ => {}
        }
        let offset = index(&settings["start_frame"]) as f64 / 30.0;
        let fast = number(&track["speed"]) != 1.0;
        let gain = 0.5 * 10f64.powf(number(&track["gain_db"]) / 20.0);
        if fast {
            let studio = &golden["studio"];
            let off = |ours: usize, theirs: &Value| ours.abs_diff(index(theirs)) as f64;
            let (first, end) = (
                off(heard.first(), &studio["first"]),
                off(heard.end(), &studio["end"]),
            );
            println!("{name}: start {first}, end {end}");
            if first > allowed.start || end > allowed.end {
                problems.push(format!("{name}: start {first} and end {end} samples off"));
            }
            continue;
        }
        problems.extend(compare(
            name,
            golden,
            &heard,
            index(&table["stride"]),
            &allowed,
            |at, level| {
                let time = at as f64 / rate;
                let level = match name {
                    "curve-range" if time < 0.17 => drawn(track, time + offset) * gain,
                    "curve-step" if time > 1.0 => drawn(track, time) * gain,
                    _ => level,
                };
                Some((level, number(&source["samples"]) / 0.9 * 0.5))
            },
        ));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn clips_cut_between_frames_like_studio() {
    let folder = tempfile::tempdir().unwrap();
    let table = table("clips.json");
    let samples = index(&table["samples"]);
    let sources: Vec<Value> = ["first.mov", "second.mov", "third.mov"]
        .iter()
        .zip(list(&table["right"]))
        .map(|(name, right)| {
            let wav = folder.path().join(format!("{name}.wav"));
            ramp(&wav, 48_000, samples, number(right) as f32);
            let movie = folder.path().join(name);
            render(
                &json!({
                    "version": 2,
                    "canvas": { "width": 64, "height": 36, "fps": { "num": 30, "den": 1 }, "frames": 60 },
                    "sources": [{ "id": "a", "path": wav, "kind": "audio" }],
                    "audio": [{ "source": "a", "start": 0 }],
                }),
                &json!({ "audio_codec": "pcm" }),
                &movie,
            );
            json!({ "id": name, "path": movie, "kind": "video" })
        })
        .collect();
    let mut problems = Vec::new();
    for golden in list(&table["goldens"]) {
        let name = golden["name"].as_str().unwrap();
        let rate = (
            index(&golden["frame_rate"][0]) as u32,
            index(&golden["frame_rate"][1]) as u32,
        );
        let fps = f64::from(rate.0) / f64::from(rate.1);
        let segments = list(&golden["segments"]);
        let clips: Vec<Value> = segments
            .iter()
            .zip(list(&golden["clips"]))
            .map(|(segment, clip)| {
                json!({
                    "source": clip["source"],
                    "start": number(&segment["output_start"]) * fps,
                    "end": number(&segment["output_end"]) * fps,
                    "in": segment["source_start"],
                    "speed": segment["rate"],
                })
            })
            .collect();
        let plan = json!({
            "version": 2,
            "canvas": { "width": 64, "height": 36, "fps": { "num": rate.0, "den": rate.1 } },
            "sources": sources,
            "clips": clips,
        });
        let timeline = Plan::parse(&plan).unwrap().resolve().unwrap();
        let picture: Vec<(usize, usize)> = (0..timeline.length)
            .map(|frame| {
                let shown: Vec<usize> = (0..timeline.layers.len())
                    .filter(|&layer| timeline.layers[layer].covers(frame))
                    .collect();
                assert_eq!(shown.len(), 1, "{name}: frame {frame}");
                let time = timeline.layers[shown[0]].source_time(frame, rate);
                (shown[0], (time * 30.0 + 1e-6).floor() as usize)
            })
            .collect();
        let studio: Vec<(usize, usize)> = list(&golden["picture"])
            .iter()
            .map(|shown| (index(&shown[0]), index(&shown[1])))
            .collect();
        if picture != studio {
            let at = picture.iter().zip(&studio).position(|(a, b)| a != b);
            problems.push(format!(
                "{name}: {} frames for {}, first difference {at:?}",
                picture.len(),
                studio.len()
            ));
        }
        let output = folder.path().join(format!("{name}.wav"));
        render(&plan, &json!({ "mode": "audio" }), &output);
        let heard = Heard::read(&output);
        let cuts: Vec<usize> = segments
            .iter()
            .map(|segment| (number(&segment["output_start"]) * 48_000.0).round() as usize)
            .collect();
        for (cut, right) in cuts.iter().zip(list(&table["right"])).skip(1) {
            let before = heard.right[cut - 1];
            let after = heard.right[*cut];
            if (after - number(right)).abs() > 0.005 || (before - after).abs() < 0.05 {
                problems.push(format!("{name}: {before} to {after} at the cut {cut}"));
            }
        }
        let allowed = Allowed {
            start: 1.0,
            end: 1.0,
            position: 1.0,
            wrap: None,
            edges: cuts.clone(),
        };
        problems.extend(compare(
            name,
            golden,
            &heard,
            index(&table["stride"]),
            &allowed,
            |at, level| {
                let clip = cuts.iter().rposition(|cut| *cut <= at).unwrap();
                (number(&segments[clip]["rate"]) == 1.0)
                    .then(|| (level, samples as f64 / 0.9 * number(&table["right"][clip])))
            },
        ));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn ranges_join_a_loop_and_a_curve_in_the_middle() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("short.wav");
    ramp(&source, 44_100, 30_871, 0.5);
    let plan = json!({
        "version": 2,
        "canvas": { "width": 64, "height": 36, "fps": { "num": 30, "den": 1 }, "frames": 90 },
        "sources": [{ "id": "a", "path": source, "kind": "audio" }],
        "audio": [{
            "source": "a", "start": 3.7, "in": 0.9, "loop": true,
            "volume": [{ "time": 0.2, "level": 1 }, { "time": 2, "level": 0.25 }],
        }],
    });
    let whole = folder.path().join("whole.wav");
    render(&plan, &json!({ "mode": "audio" }), &whole);
    let whole = Heard::read(&whole);
    assert_eq!(whole.end(), 144_000);
    let part = folder.path().join("part.wav");
    render(
        &plan,
        &json!({ "mode": "audio", "start_frame": 50, "end_frame": 80 }),
        &part,
    );
    let part = Heard::read(&part);
    assert_eq!(part.left, whole.left[80_000..128_000]);
    assert_eq!(part.right, whole.right[80_000..128_000]);
}

#[test]
fn the_later_of_two_points_at_one_time_wins_from_that_sample_on() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("flat.wav");
    ramp(&source, 48_000, 96_000, 0.5);
    let output = folder.path().join("jump.wav");
    render(
        &json!({
            "version": 2,
            "canvas": { "width": 64, "height": 36, "fps": { "num": 30, "den": 1 }, "frames": 60 },
            "sources": [{ "id": "a", "path": source, "kind": "audio" }],
            "audio": [{
                "source": "a", "start": 0,
                "volume": [
                    { "time": 0, "level": 1 },
                    { "time": 1, "level": 1 },
                    { "time": 1, "level": 0.75 },
                    { "time": 1, "level": 0.25 },
                ],
            }],
        }),
        &json!({ "mode": "audio" }),
        &output,
    );
    let heard = Heard::read(&output);
    let level = |range: std::ops::Range<usize>, level: f64| {
        heard.right[range]
            .iter()
            .all(|heard| (heard - level).abs() < 1e-6)
    };
    assert!(level(0..48_000, 0.5));
    assert!(level(48_000..96_000, 0.125));
}

#[test]
fn timing_fields_are_checked() {
    let plan = |version: u32, audio: Value| {
        Plan::parse(&json!({
            "version": version,
            "canvas": { "width": 64, "height": 36, "fps": { "num": 30, "den": 1 }, "frames": 90 },
            "sources": [{ "id": "a", "path": "a.wav", "kind": "audio" }],
            "audio": [audio],
        }))
        .and_then(Plan::resolve)
        .map(|_| ())
        .map_err(|error| error.to_string())
    };
    let cases = [
        (1, json!({ "source": "a", "start": 1.5 }), "version"),
        (
            1,
            json!({ "source": "a", "start": 1, "loop": true }),
            "version",
        ),
        (
            1,
            json!({ "source": "a", "start": 1, "volume": [{ "time": 0, "level": 1 }] }),
            "version",
        ),
        (2, json!({ "source": "a", "start": -0.5 }), "start"),
        (2, json!({ "source": "a", "start": 90 }), "last frame"),
        (
            2,
            json!({ "source": "a", "start": 0, "volume": [{ "time": 0, "level": 1.5 }] }),
            "level",
        ),
        (
            2,
            json!({ "source": "a", "start": 0, "volume": [{ "time": 1, "level": 1 }, { "time": 0, "level": 1 }] }),
            "order",
        ),
    ];
    for (version, audio, reason) in cases {
        let error = plan(version, audio.clone()).unwrap_err();
        assert!(error.contains(reason), "{audio}: {error}");
    }
    assert!(plan(1, json!({ "source": "a", "start": 1 })).is_ok());
    assert!(plan(2, json!({ "source": "a", "start": 89.5, "loop": true })).is_ok());
}
