use std::fs;
use std::io::{BufReader, Write};
use std::os::unix::fs::{FileExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::super::timeline::{Plan, changed_ranges};
use super::{HEADER, RING_FOLDER, session};

struct Lines {
    tx: Sender<Value>,
    buffer: Vec<u8>,
}

impl Write for Lines {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buffer.extend_from_slice(data);
        while let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            if let Ok(value) = serde_json::from_slice::<Value>(&line) {
                drop(self.tx.send(value));
            }
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Driver {
    input: Option<std::io::PipeWriter>,
    events: Receiver<Value>,
    done: Option<std::thread::JoinHandle<()>>,
}

impl Driver {
    fn start(root: &Path) -> Self {
        let (reader, writer) = std::io::pipe().unwrap();
        let (tx, rx) = channel();
        let out: Arc<Mutex<dyn Write + Send>> = Arc::new(Mutex::new(Lines {
            tx,
            buffer: Vec::new(),
        }));
        let root = root.to_path_buf();
        let done = std::thread::spawn(move || {
            session(move || BufReader::new(reader), &out, &root);
        });
        let driver = Self {
            input: Some(writer),
            events: rx,
            done: Some(done),
        };
        let hello = driver.next();
        assert_eq!(hello["event"], json!("hello"));
        assert_eq!(hello["kimoyo"], json!(env!("CARGO_PKG_VERSION")));
        driver
    }

    fn send(&mut self, message: Value) {
        let input = self.input.as_mut().unwrap();
        writeln!(input, "{message}").unwrap();
        input.flush().unwrap();
    }

    fn next(&self) -> Value {
        self.events
            .recv_timeout(Duration::from_secs(30))
            .expect("the session went quiet")
    }

    fn reply(&self, id: u64) -> Value {
        loop {
            let message = self.next();
            if message["id"] == json!(id) {
                return message;
            }
        }
    }

    fn event(&self, name: &str) -> Value {
        loop {
            let message = self.next();
            if message["event"] == json!(name) {
                return message;
            }
        }
    }

    fn finish(mut self) {
        drop(self.input.take());
        self.done.take().unwrap().join().unwrap();
    }
}

fn picture(path: &Path, color: [u8; 3]) -> PathBuf {
    image::RgbImage::from_pixel(64, 48, image::Rgb(color))
        .save(path)
        .unwrap();
    path.to_path_buf()
}

fn plan(dir: &Path, frames: u64) -> Value {
    let red = picture(&dir.join("red.png"), [220, 30, 30]);
    let blue = picture(&dir.join("blue.png"), [30, 30, 220]);
    json!({
        "version": 1,
        "canvas": { "width": 320, "height": 240, "fps": { "num": 10, "den": 1 }, "frames": frames },
        "sources": [
            { "id": "red", "path": red, "kind": "image" },
            { "id": "blue", "path": blue, "kind": "image" },
        ],
        "clips": [
            { "source": "red", "start": 0, "end": frames / 2, "fit": "stretch" },
            { "source": "blue", "start": frames / 2, "end": frames, "fit": "stretch" },
        ],
    })
}

fn slot_pixel(path: &Path, slot_bytes: u64, slot: u64) -> (u64, [u8; 4]) {
    let file = fs::File::open(path).unwrap();
    let mut header = [0u8; 64];
    file.read_exact_at(&mut header, slot * slot_bytes).unwrap();
    assert_eq!(&header[0..4], b"KMYR");
    let frame = u64::from_le_bytes(header[16..24].try_into().unwrap());
    let width = u64::from(u32::from_le_bytes(header[24..28].try_into().unwrap()));
    let mut pixel = [0u8; 4];
    file.read_exact_at(
        &mut pixel,
        slot * slot_bytes + HEADER + (width * 10 + 10) * 4,
    )
    .unwrap();
    (frame, pixel)
}

fn close(actual: [u8; 4], bgr: [u8; 3]) -> bool {
    actual
        .iter()
        .zip(bgr)
        .all(|(a, b)| (i16::from(*a) - i16::from(b)).abs() <= 12)
}

#[test]
fn seeks_land_exact_frames_in_the_ring_and_closing_stdin_removes_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("tmp");
    let mut driver = Driver::start(&root);
    driver.send(json!({ "id": 1, "command": "open", "plan": plan(dir.path(), 20), "audio": { "device": "none" }, "preview": { "max_width": 160, "max_height": 160 } }));
    let opened = driver.reply(1);
    assert_eq!(opened["ok"], json!(true), "{opened}");
    assert_eq!(
        (opened["width"].clone(), opened["height"].clone()),
        (json!(160), json!(120))
    );
    assert_eq!(opened["frames"], json!(20));
    let ring = PathBuf::from(opened["ring"]["path"].as_str().unwrap());
    let slot_bytes = opened["ring"]["slot_bytes"].as_u64().unwrap();
    let folder = ring.parent().unwrap().to_path_buf();
    assert_eq!(
        fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(&ring).unwrap().permissions().mode() & 0o777,
        0o600
    );
    for (id, frame, bgr) in [(2, 3, [30, 30, 220]), (3, 15, [220, 30, 30])] {
        driver.send(json!({ "id": id, "command": "seek", "frame": frame }));
        let shown = driver.event("frame");
        assert_eq!(driver.reply(id)["frame"], json!(frame));
        let slot = shown["slot"].as_u64().unwrap();
        let (stored, pixel) = slot_pixel(&ring, slot_bytes, slot);
        assert_eq!(stored, frame);
        assert!(close(pixel, bgr), "frame {frame}: {pixel:?}");
        driver.send(json!({ "command": "release", "slot": slot }));
    }
    let still = dir.path().join("still.png");
    driver.send(json!({ "id": 4, "command": "still", "frame": 12, "width": 64, "height": 48, "output": still }));
    assert_eq!(driver.reply(4)["ok"], json!(true));
    let image = image::open(&still).unwrap().to_rgb8();
    assert_eq!((image.width(), image.height()), (64, 48));
    driver.send(json!({ "id": 5, "command": "seek", "frame": 40 }));
    assert_eq!(driver.reply(5)["error"]["kind"], json!("invalid"));
    driver.finish();
    assert!(!folder.exists());
}

#[test]
fn a_burst_of_seeks_only_renders_the_last_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::start(&dir.path().join("tmp"));
    driver.send(json!({ "id": 1, "command": "open", "plan": plan(dir.path(), 20), "audio": { "device": "none" } }));
    assert_eq!(driver.reply(1)["ok"], json!(true));
    let burst: String = (2..7)
        .map(|id| json!({ "id": id, "command": "seek", "frame": id }).to_string() + "\n")
        .collect();
    let input = driver.input.as_mut().unwrap();
    input.write_all(burst.as_bytes()).unwrap();
    input.flush().unwrap();
    let mut frames = Vec::new();
    loop {
        let message = driver.next();
        if message["event"] == json!("frame") {
            frames.push(message["frame"].as_u64().unwrap());
        }
        if message["id"] == json!(6) {
            assert_eq!(message["frame"], json!(6));
            break;
        }
    }
    while let Ok(message) = driver.events.recv_timeout(Duration::from_millis(300)) {
        if message["event"] == json!("frame") {
            frames.push(message["frame"].as_u64().unwrap());
        }
    }
    assert!(frames.len() < 5 && frames.contains(&6), "{frames:?}");
    driver.finish();
}

#[test]
fn playback_runs_to_the_end_on_the_host_clock() {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::start(&dir.path().join("tmp"));
    driver.send(json!({ "id": 1, "command": "open", "plan": plan(dir.path(), 10), "audio": { "device": "none" } }));
    assert_eq!(driver.reply(1)["ok"], json!(true));
    driver.send(json!({ "id": 2, "command": "play", "rate": 2 }));
    let mut frames = Vec::new();
    let mut clocks = Vec::new();
    loop {
        let message = driver.next();
        match message["event"].as_str() {
            Some("frame") => {
                frames.push(message["frame"].as_u64().unwrap());
                driver.send(json!({ "command": "release", "slot": message["slot"] }));
            }
            Some("clock") if message["playing"] == json!(true) => clocks.push((
                message["host_time"].as_u64().unwrap(),
                message["seconds"].as_f64().unwrap(),
            )),
            Some("ended") => break,
            _ => {}
        }
    }
    assert!(
        frames.windows(2).all(|pair| pair[0] < pair[1]),
        "{frames:?}"
    );
    assert!(frames.len() >= 8, "{frames:?}");
    assert!(clocks.len() >= 3, "{clocks:?}");
    for pair in clocks.windows(2) {
        let ((host_a, seconds_a), (host_b, seconds_b)) = (pair[0], pair[1]);
        let expected = (host_b - host_a) as f64 * 2.0 / 1e9;
        assert!(
            ((seconds_b - seconds_a) - expected).abs() < 0.002,
            "{clocks:?}"
        );
    }
    driver.send(json!({ "id": 3, "command": "close" }));
    assert_eq!(driver.reply(3)["ok"], json!(true));
    driver.finish();
}

#[test]
fn opening_removes_rings_left_by_dead_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("tmp");
    let stale = root.join(RING_FOLDER).join("999999-0");
    fs::create_dir_all(&stale).unwrap();
    fs::write(stale.join("ring"), b"left over").unwrap();
    let mut driver = Driver::start(&root);
    driver.send(json!({ "id": 1, "command": "open", "plan": plan(dir.path(), 4), "audio": { "device": "none" } }));
    assert_eq!(driver.reply(1)["ok"], json!(true));
    assert!(!stale.exists());
    driver.send(json!({ "id": 2, "command": "open", "plan": plan(dir.path(), 4), "audio": { "device": "speakers" } }));
    assert_eq!(driver.reply(2)["error"]["kind"], json!("unsupported"));
    driver.finish();
}

#[test]
fn updates_report_only_the_frames_that_changed() {
    let dir = tempfile::tempdir().unwrap();
    let base = plan(dir.path(), 20);
    let mut moved = base.clone();
    moved["clips"][1]["start"] = json!(12);
    let old = Plan::parse(&base).unwrap().resolve().unwrap();
    let new = Plan::parse(&moved).unwrap().resolve().unwrap();
    assert_eq!(changed_ranges(&old, &new), vec![[10, 20]]);
    assert_eq!(changed_ranges(&old, &old), Vec::<[u64; 2]>::new());
    let mut longer = base.clone();
    longer["canvas"]["frames"] = json!(30);
    let longer = Plan::parse(&longer).unwrap().resolve().unwrap();
    assert_eq!(changed_ranges(&old, &longer), vec![[20, 30]]);
    let mut wider = base;
    wider["canvas"]["width"] = json!(640);
    let wider = Plan::parse(&wider).unwrap().resolve().unwrap();
    assert_eq!(changed_ranges(&old, &wider), vec![[0, 20]]);
}

#[cfg(target_os = "macos")]
#[test]
fn playback_with_sound_follows_the_audio_device() {
    if cfg!(target_arch = "x86_64") {
        println!(
            "skipped: the Intel Macs that run these tests are virtual Macs without an audio device, so playback cannot keep real time"
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let tone = dir.path().join("tone.wav");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&tone, spec).unwrap();
    for index in 0..48_000 {
        let value = (std::f64::consts::TAU * 440.0 * f64::from(index) / 48_000.0).sin() * 0.2;
        writer.write_sample((value * 32_767.0) as i16).unwrap();
        writer.write_sample((value * 32_767.0) as i16).unwrap();
    }
    writer.finalize().unwrap();
    let mut plan = plan(dir.path(), 10);
    plan["sources"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "tone", "path": tone, "kind": "audio" }));
    plan["audio"] = json!([{ "source": "tone", "start": 0 }]);
    let mut driver = Driver::start(&dir.path().join("tmp"));
    driver.send(
        json!({ "id": 1, "command": "open", "plan": plan, "audio": { "device": "default" } }),
    );
    assert_eq!(driver.reply(1)["ok"], json!(true));
    driver.send(json!({ "id": 2, "command": "volume", "gain_db": -12 }));
    assert_eq!(driver.reply(2)["ok"], json!(true));
    let started = super::now_ns();
    driver.send(json!({ "id": 3, "command": "play" }));
    let mut frames = Vec::new();
    loop {
        let message = driver.next();
        match message["event"].as_str() {
            Some("frame") => {
                frames.push(message["frame"].as_u64().unwrap());
                driver.send(json!({ "command": "release", "slot": message["slot"] }));
            }
            Some("ended") => break,
            _ => {}
        }
    }
    let elapsed = (super::now_ns() - started) as f64 / 1e9;
    assert!(elapsed > 0.8 && elapsed < 3.0, "{elapsed}");
    assert!(frames.len() >= 8, "{frames:?}");
    driver.finish();
}

fn luma_at(path: &Path, slot_bytes: u64, slot: u64, (x, y): (u64, u64)) -> u8 {
    let file = fs::File::open(path).unwrap();
    let mut header = [0u8; 64];
    file.read_exact_at(&mut header, slot * slot_bytes).unwrap();
    let width = u64::from(u32::from_le_bytes(header[24..28].try_into().unwrap()));
    let mut pixel = [0u8; 4];
    file.read_exact_at(&mut pixel, slot * slot_bytes + HEADER + (width * y + x) * 4)
        .unwrap();
    pixel[1]
}

#[test]
fn scrub_seeks_show_the_keyframe_then_refine_to_the_exact_frame() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("clip.mp4");
    super::super::h264_tests::bt709_fixture(&source);
    let mut driver = Driver::start(&dir.path().join("tmp"));
    driver.send(
        json!({ "id": 1, "command": "open", "audio": { "device": "none" }, "plan": {
        "version": 1,
        "canvas": { "width": 192, "height": 108, "fps": { "num": 25, "den": 1 } },
        "sources": [{ "id": "clip", "path": source, "kind": "video" }],
        "clips": [{ "source": "clip", "start": 0, "end": 64, "fit": "stretch" }],
    } }),
    );
    let opened = driver.reply(1);
    assert_eq!(opened["ok"], json!(true), "{opened}");
    let ring = PathBuf::from(opened["ring"]["path"].as_str().unwrap());
    let slot_bytes = opened["ring"]["slot_bytes"].as_u64().unwrap();
    let inside_the_box_at_13 = (44, 45);
    driver.send(json!({ "id": 2, "command": "seek", "frame": 13, "exact": false }));
    let rough = driver.event("frame");
    assert_eq!(
        (rough["frame"].clone(), rough["exact"].clone()),
        (json!(13), json!(false))
    );
    assert_eq!(driver.reply(2)["exact"], json!(false));
    let slot = rough["slot"].as_u64().unwrap();
    let keyframe_luma = luma_at(&ring, slot_bytes, slot, inside_the_box_at_13);
    driver.send(json!({ "command": "release", "slot": slot }));
    let refined = driver.event("frame");
    assert_eq!(
        (refined["frame"].clone(), refined["exact"].clone()),
        (json!(13), json!(true))
    );
    let slot = refined["slot"].as_u64().unwrap();
    let exact_luma = luma_at(&ring, slot_bytes, slot, inside_the_box_at_13);
    assert!(
        exact_luma > 225 && keyframe_luma < 200,
        "{keyframe_luma} {exact_luma}"
    );
    driver.send(json!({ "command": "release", "slot": slot }));
    driver.send(json!({ "id": 3, "command": "seek", "frame": 40, "exact": false }));
    driver.send(json!({ "id": 4, "command": "seek", "frame": 50, "exact": false }));
    let mut shown = Vec::new();
    while let Ok(message) = driver.events.recv_timeout(Duration::from_millis(800)) {
        if message["event"] == json!("frame") {
            shown.push((
                message["frame"].as_u64().unwrap(),
                message["exact"] == json!(true),
            ));
            driver.send(json!({ "command": "release", "slot": message["slot"] }));
        }
    }
    assert_eq!(shown.last(), Some(&(50, true)), "{shown:?}");
    assert!(!shown.contains(&(40, true)), "{shown:?}");
    driver.finish();
}

fn seek(driver: &mut Driver, id: u64, frame: u64, exact: bool) -> bool {
    driver.send(json!({ "id": id, "command": "seek", "frame": frame, "exact": exact }));
    let shown = driver.event("frame");
    driver.send(json!({ "command": "release", "slot": shown["slot"] }));
    let reply = driver.reply(id);
    assert_eq!(reply["frame"], json!(frame));
    reply["exact"] == json!(true)
}

#[test]
fn cached_frames_answer_scrubs_exactly_and_updates_drop_only_changed_ranges() {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::start(&dir.path().join("tmp"));
    let first = plan(dir.path(), 20);
    driver
        .send(json!({ "id": 1, "command": "open", "plan": first, "audio": { "device": "none" } }));
    assert_eq!(driver.reply(1)["ok"], json!(true));
    assert!(seek(&mut driver, 2, 3, true));
    assert!(seek(&mut driver, 3, 15, true));
    assert!(seek(&mut driver, 4, 3, false));
    assert!(seek(&mut driver, 5, 15, false));
    let mut second = plan(dir.path(), 20);
    second["clips"][1]["fit"] = json!("fit");
    driver.send(json!({ "id": 6, "command": "update", "plan": second }));
    let updated = driver.reply(6);
    assert_eq!(updated["changed"], json!([[10, 20]]), "{updated}");
    assert!(seek(&mut driver, 7, 3, false));
    assert!(!seek(&mut driver, 8, 15, false));
    driver.finish();
}
