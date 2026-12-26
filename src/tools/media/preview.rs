use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, Write};
use std::os::unix::fs::{DirBuilderExt, FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use clap::{ArgMatches, Command};
use serde_json::{Map, Value, json};

use super::common::invalid;
use super::dsp::{Chain, Stage, Stretch};
use super::h264::Picture;
#[cfg(target_os = "macos")]
use super::preview_audio::{Feed, Output};
#[cfg(not(target_os = "macos"))]
use super::preview_no_audio::{Feed, Output};
use super::timeline::{
    Media, Plan, RATE, Timeline, changed_ranges, render_frames, render_images, render_snapped,
};
use super::timeline_sound::{PREVIEW, mix_blocks};
use crate::spec::ErrorKind;

const PROTOCOL: u32 = 1;
const HEADER: u64 = 64;
const MAGIC: &[u8; 4] = b"KMYR";
const BGRA8: u32 = 1;
const SLOTS: usize = 4;
const PREVIEW_MAX: (usize, usize) = (1280, 1280);
const SIDE_LIMIT: usize = 8192;
const CHUNK: usize = 15;
const CLOCK_TICK: Duration = Duration::from_millis(33);
const AUDIO_AHEAD: f64 = 0.5;
const AUDIO_PREROLL: f64 = 0.1;
const PREROLL_WAIT: Duration = Duration::from_millis(300);
const REFINE_AFTER: Duration = Duration::from_millis(120);
const CACHE_BYTES: usize = 256 << 20;
const RING_FOLDER: &str = "kimoyo-preview";

static RINGS: AtomicU64 = AtomicU64::new(0);

pub fn command() -> Command {
    Command::new("timeline-preview").hide(true).about(
        "Play a timeline-render plan for an editor over JSON lines on standard input and output",
    )
}

pub fn run(_matches: &ArgMatches) -> Result<()> {
    let root = std::env::temp_dir();
    fs::create_dir_all(&root).with_context(|| format!("cannot create {}", root.display()))?;
    let out: Arc<Mutex<dyn Write + Send>> = Arc::new(Mutex::new(std::io::stdout()));
    session(|| std::io::stdin().lock(), &out, &root);
    Ok(())
}

pub(super) fn now_ns() -> u64 {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

fn send(out: &Mutex<dyn Write + Send>, value: &Value) {
    if let Ok(mut out) = out.lock() {
        drop(writeln!(out, "{value}"));
        drop(out.flush());
    }
}

fn failure(error: &anyhow::Error) -> Value {
    let kind = match ErrorKind::of(error) {
        ErrorKind::Invalid => "invalid",
        ErrorKind::Unsupported => "unsupported",
        _ => "failed",
    };
    json!({ "kind": kind, "message": format!("{error:#}") })
}

fn alive(pid: i32) -> bool {
    rustix::process::Pid::from_raw(pid).is_none_or(|pid| {
        !matches!(
            rustix::process::test_kill_process(pid),
            Err(rustix::io::Errno::SRCH)
        )
    })
}

pub(super) struct Ring {
    folder: PathBuf,
    path: PathBuf,
    file: File,
    slot_bytes: u64,
    held: Mutex<Vec<bool>>,
    freed: Condvar,
    sequence: AtomicU64,
}

impl Ring {
    pub(super) fn create(root: &Path, slot_bytes: u64) -> Result<Self> {
        let base = root.join(RING_FOLDER);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&base)
            .with_context(|| format!("cannot create {}", base.display()))?;
        let own = std::process::id();
        if let Ok(entries) = fs::read_dir(&base) {
            for entry in entries.flatten() {
                let Some(pid) = entry
                    .file_name()
                    .to_str()
                    .and_then(|name| name.split('-').next())
                    .and_then(|pid| pid.parse::<i32>().ok())
                else {
                    continue;
                };
                if pid as u32 != own && !alive(pid) {
                    drop(fs::remove_dir_all(entry.path()));
                }
            }
        }
        let index = RINGS.fetch_add(1, Ordering::Relaxed);
        let folder = base.join(format!("{own}-{index}"));
        drop(fs::remove_dir_all(&folder));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
        let path = folder.join("ring");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .with_context(|| format!("cannot create {}", path.display()))?;
        file.set_len(slot_bytes * SLOTS as u64)?;
        Ok(Self {
            folder,
            path,
            file,
            slot_bytes,
            held: Mutex::new(vec![false; SLOTS]),
            freed: Condvar::new(),
            sequence: AtomicU64::new(0),
        })
    }

    fn acquire(&self, stop: &AtomicBool) -> Result<Option<usize>> {
        let mut held = self
            .held
            .lock()
            .map_err(|_| anyhow!("the frame ring broke"))?;
        loop {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            if let Some(slot) = held.iter().position(|taken| !taken) {
                held[slot] = true;
                return Ok(Some(slot));
            }
            held = self
                .freed
                .wait_timeout(held, Duration::from_millis(20))
                .map_err(|_| anyhow!("the frame ring broke"))?
                .0;
        }
    }

    fn release(&self, slot: usize) {
        if let Ok(mut held) = self.held.lock()
            && let Some(taken) = held.get_mut(slot)
        {
            *taken = false;
            self.freed.notify_all();
        }
    }

    fn write(&self, slot: usize, frame: u64, picture: &Picture) -> Result<u64> {
        let (width, height) = (picture.width, picture.height);
        let pixels = bgra(picture);
        let offset = slot as u64 * self.slot_bytes;
        if HEADER + pixels.len() as u64 > self.slot_bytes {
            return Err(anyhow!(
                "internal error: a preview frame is larger than its slot"
            ));
        }
        self.file.write_all_at(&pixels, offset + HEADER)?;
        let sequence = self.sequence.fetch_add(1, Ordering::Relaxed) + 1;
        let mut header = [0u8; HEADER as usize];
        header[0..4].copy_from_slice(MAGIC);
        header[4..8].copy_from_slice(&PROTOCOL.to_le_bytes());
        header[8..16].copy_from_slice(&sequence.to_le_bytes());
        header[16..24].copy_from_slice(&frame.to_le_bytes());
        header[24..28].copy_from_slice(&(width as u32).to_le_bytes());
        header[28..32].copy_from_slice(&(height as u32).to_le_bytes());
        header[32..36].copy_from_slice(&(width as u32 * 4).to_le_bytes());
        header[36..40].copy_from_slice(&BGRA8.to_le_bytes());
        header[40..44].copy_from_slice(&1u32.to_le_bytes());
        self.file.write_all_at(&header, offset)?;
        Ok(sequence)
    }
}

impl Drop for Ring {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.folder));
    }
}

pub(super) fn bgra(picture: &Picture) -> Vec<u8> {
    let chroma_w = picture.width.div_ceil(2);
    let mut out = Vec::with_capacity(picture.width * picture.height * 4);
    for row in 0..picture.height {
        for column in 0..picture.width {
            let luma = (f32::from(picture.y[row * picture.width + column]) - 16.0) * 255.0 / 219.0;
            let at = row / 2 * chroma_w + column / 2;
            let cb = (f32::from(picture.u[at]) - 128.0) * 255.0 / 224.0;
            let cr = (f32::from(picture.v[at]) - 128.0) * 255.0 / 224.0;
            let clamp = |value: f32| value.round().clamp(0.0, 255.0) as u8;
            out.push(clamp(luma + 1.8556 * cb));
            out.push(clamp(luma - 0.1873 * cb - 0.4681 * cr));
            out.push(clamp(luma + 1.5748 * cr));
            out.push(255);
        }
    }
    out
}

struct Shared {
    timeline: Timeline,
    media: Media,
}

#[derive(Default)]
struct Cache {
    pictures: HashMap<u64, Picture>,
    order: VecDeque<u64>,
    bytes: usize,
}

impl Cache {
    fn get(&mut self, frame: u64) -> Option<Picture> {
        let picture = self.pictures.get(&frame)?.clone();
        self.order.retain(|kept| *kept != frame);
        self.order.push_back(frame);
        Some(picture)
    }

    fn put(&mut self, frame: u64, picture: Picture) {
        if let Some(old) = self.pictures.remove(&frame) {
            self.bytes -= size_of_picture(&old);
            self.order.retain(|kept| *kept != frame);
        }
        self.bytes += size_of_picture(&picture);
        self.pictures.insert(frame, picture);
        self.order.push_back(frame);
        while self.bytes > CACHE_BYTES {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(old) = self.pictures.remove(&oldest) {
                self.bytes -= size_of_picture(&old);
            }
        }
    }

    fn keep(&mut self, unchanged: impl Fn(u64) -> bool) {
        let dropped: Vec<u64> = self
            .pictures
            .keys()
            .copied()
            .filter(|frame| !unchanged(*frame))
            .collect();
        for frame in dropped {
            if let Some(old) = self.pictures.remove(&frame) {
                self.bytes -= size_of_picture(&old);
            }
        }
        self.order.retain(|frame| unchanged(*frame));
    }
}

const fn size_of_picture(picture: &Picture) -> usize {
    picture.y.len() + picture.u.len() + picture.v.len()
}

#[derive(Clone, Copy)]
struct Course {
    from: u64,
    end: u64,
    looped: Option<(u64, u64)>,
}

impl Course {
    fn new(from: u64, length: u64, looped: Option<(u64, u64)>) -> Self {
        let end = looped
            .map_or(length, |(_, last)| last.min(length))
            .max(from);
        Self { from, end, looped }
    }

    fn frame(self, index: u64) -> Option<u64> {
        let lead = self.end - self.from;
        if index < lead {
            return Some(self.from + index);
        }
        let (first, last) = self.looped?;
        (last > first).then(|| first + (index - lead) % (last - first))
    }

    fn runs(self) -> impl Iterator<Item = (u64, u64)> {
        let lead = (self.from < self.end).then_some((self.from, self.end));
        let rest = self
            .looped
            .filter(|(first, last)| last > first)
            .map(std::iter::repeat);
        lead.into_iter().chain(rest.into_iter().flatten())
    }
}

struct Player {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    course: Course,
    anchor: Arc<AtomicU64>,
    rate: f64,
    step: f64,
    output: Arc<Mutex<Option<Output>>>,
}

impl Player {
    fn position(&self, length: u64) -> u64 {
        let elapsed = now_ns().saturating_sub(self.anchor.load(Ordering::Relaxed)) as f64;
        self.course
            .frame((elapsed / self.step) as u64)
            .unwrap_or_else(|| length.saturating_sub(1))
            .min(length.saturating_sub(1))
    }

    fn set_gain(&self, gain: f32) {
        if let Ok(output) = self.output.lock()
            && let Some(output) = output.as_ref()
        {
            output.set_gain(gain);
        }
    }

    fn halt(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            drop(thread.join());
        }
        if let Ok(mut output) = self.output.lock() {
            output.take();
        }
    }
}

struct State {
    full: Timeline,
    shared: Arc<Shared>,
    max: (usize, usize),
    ring: Arc<Ring>,
    playhead: u64,
    looped: Option<(u64, u64)>,
    player: Option<Player>,
    audio: bool,
    gain: f32,
    refine: Option<u64>,
    cache: Cache,
}

fn frame_ns(timeline: &Timeline, rate: f64) -> f64 {
    f64::from(timeline.rate.1) / f64::from(timeline.rate.0) * 1e9 / rate
}

fn plan_of(fields: &Map<String, Value>) -> Result<Plan> {
    match (
        fields.get("plan"),
        fields.get("plan_file").and_then(Value::as_str),
    ) {
        (Some(Value::String(text)), None) => Plan::read(text),
        (Some(value), None) => Plan::parse(value),
        (None, Some(path)) => {
            Plan::read(&fs::read_to_string(path).with_context(|| format!("cannot read {path}"))?)
        }
        _ => Err(invalid("give exactly one of `plan` and `plan_file`")),
    }
}

fn number(fields: &Map<String, Value>, key: &str) -> Option<f64> {
    fields.get(key).and_then(Value::as_f64)
}

fn frame_of(fields: &Map<String, Value>, length: u64) -> Result<u64> {
    let frame = fields
        .get("frame")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid("`frame` must be a frame number"))?;
    if frame >= length {
        return Err(invalid(format!(
            "frame {frame} is past the end of the {length} frame timeline"
        )));
    }
    Ok(frame)
}

fn preview_size(fields: &Map<String, Value>) -> Result<(usize, usize)> {
    let preview = fields.get("preview").and_then(Value::as_object);
    let side = |key: &str, default: usize| -> Result<usize> {
        let value = preview
            .and_then(|preview| preview.get(key))
            .and_then(Value::as_u64)
            .map_or(default, |value| value as usize);
        if !(16..=SIDE_LIMIT).contains(&value) {
            return Err(invalid(format!(
                "`preview.{key}` must be from 16 to {SIDE_LIMIT}"
            )));
        }
        Ok(value)
    };
    Ok((
        side("max_width", PREVIEW_MAX.0)?,
        side("max_height", PREVIEW_MAX.1)?,
    ))
}

fn open_media(full: &Timeline, max: (usize, usize)) -> Result<Arc<Shared>> {
    let timeline = full.fitted(max);
    let media = Media::open(&timeline, None)?;
    Ok(Arc::new(Shared { timeline, media }))
}

fn show(
    session: &mut State,
    out: &Mutex<dyn Write + Send>,
    frame: u64,
    exact: bool,
) -> Result<bool> {
    let shared = &session.shared;
    let (picture, exact) = if let Some(cached) = session.cache.get(frame) {
        (cached, true)
    } else {
        let mut picture = None;
        let mut keep = |_, rendered| {
            picture = Some(rendered);
            Ok(())
        };
        if exact {
            render_frames(&shared.timeline, &shared.media, &[frame], &mut keep)?;
        } else {
            render_snapped(&shared.timeline, &shared.media, frame, &mut keep)?;
        }
        let picture = picture.ok_or_else(|| anyhow!("internal error: no frame was rendered"))?;
        if exact {
            session.cache.put(frame, picture.clone());
        }
        (picture, exact)
    };
    let ring = &session.ring;
    let Some(slot) = ring.acquire(&AtomicBool::new(false))? else {
        return Ok(exact);
    };
    let sequence = ring.write(slot, frame, &picture)?;
    send(
        out,
        &json!({ "event": "frame", "slot": slot, "frame": frame, "sequence": sequence, "presented_at": now_ns(), "exact": exact }),
    );
    Ok(exact)
}

fn sound_thread(
    shared: Arc<Shared>,
    course: Course,
    rate: f64,
    feed: Arc<Feed>,
    stop: Arc<AtomicBool>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut chain = ((rate - 1.0).abs() > f64::EPSILON)
            .then(|| Chain::new(vec![Box::new(Stretch::new(2, RATE, rate)) as Box<dyn Stage>]));
        for (first, last) in course.runs() {
            let outcome = mix_blocks(&shared.timeline, (first, last), PREVIEW, &mut |block| {
                while feed.buffered_seconds(RATE) > AUDIO_AHEAD {
                    if stop.load(Ordering::Relaxed) {
                        return Err(anyhow!("stopped"));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                if stop.load(Ordering::Relaxed) {
                    return Err(anyhow!("stopped"));
                }
                let block: Vec<f32> = block.iter().map(|sample| sample.clamp(-1.0, 1.0)).collect();
                match chain.as_mut() {
                    Some(chain) => feed.push(chain.push(&block)?),
                    None => feed.push(&block),
                }
                Ok(())
            });
            if outcome.is_err() || stop.load(Ordering::Relaxed) {
                return;
            }
        }
        if let Some(chain) = chain.as_mut()
            && let Ok(rest) = chain.finish()
        {
            feed.push(rest);
        }
        feed.finish();
    })
}

fn start(state: &mut State, out: &Arc<Mutex<dyn Write + Send>>, from: u64, rate: f64) -> Player {
    let stop = Arc::new(AtomicBool::new(false));
    let shared = Arc::clone(&state.shared);
    let ring = Arc::clone(&state.ring);
    let length = shared.timeline.length;
    let step = frame_ns(&shared.timeline, rate);
    let course = Course::new(from, length, state.looped);
    let anchor = Arc::new(AtomicU64::new(now_ns()));
    let output: Arc<Mutex<Option<Output>>> = Arc::new(Mutex::new(None));
    let mut threads = Vec::new();
    if state.audio && !shared.timeline.sounds.is_empty() {
        let feed = Feed::new();
        threads.push(sound_thread(
            Arc::clone(&shared),
            course,
            rate,
            Arc::clone(&feed),
            Arc::clone(&stop),
        ));
        let started = now_ns();
        while feed.buffered_seconds(RATE) < AUDIO_PREROLL
            && now_ns().saturating_sub(started) < PREROLL_WAIT.as_nanos() as u64
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        match Output::start(feed, RATE, state.gain) {
            Ok(started) => {
                anchor.store(now_ns(), Ordering::Relaxed);
                if let Ok(mut slot) = output.lock() {
                    *slot = Some(started);
                }
            }
            Err(error) => send(out, &json!({ "event": "error", "error": failure(&error) })),
        }
    }
    let render = {
        let (stop, out, anchor) = (Arc::clone(&stop), Arc::clone(out), Arc::clone(&anchor));
        std::thread::spawn(move || {
            let mut index = 0u64;
            while let Some(first) = course.frame(index) {
                let mut chunk = vec![first];
                while chunk.len() < CHUNK
                    && course.frame(index + chunk.len() as u64) == Some(first + chunk.len() as u64)
                {
                    chunk.push(first + chunk.len() as u64);
                }
                let base = index;
                let outcome = render_frames(
                    &shared.timeline,
                    &shared.media,
                    &chunk,
                    &mut |frame, picture| {
                        if stop.load(Ordering::Relaxed) {
                            return Err(anyhow!("stopped"));
                        }
                        let position = base + (frame - first);
                        let due = anchor.load(Ordering::Relaxed) + (position as f64 * step) as u64;
                        if now_ns() > due + step as u64 {
                            return Ok(());
                        }
                        let Some(slot) = ring.acquire(&stop)? else {
                            return Err(anyhow!("stopped"));
                        };
                        let sequence = ring.write(slot, frame, &picture)?;
                        send(
                            &out,
                            &json!({ "event": "frame", "slot": slot, "frame": frame, "sequence": sequence, "presented_at": due }),
                        );
                        Ok(())
                    },
                );
                if let Err(error) = outcome {
                    if !stop.load(Ordering::Relaxed) {
                        send(&out, &json!({ "event": "error", "error": failure(&error) }));
                    }
                    return;
                }
                index += chunk.len() as u64;
            }
        })
    };
    threads.push(render);
    let clock = {
        let (stop, out, anchor, output) = (
            Arc::clone(&stop),
            Arc::clone(out),
            Arc::clone(&anchor),
            Arc::clone(&output),
        );
        let (num, den) = state.shared.timeline.rate;
        std::thread::spawn(move || {
            let mut starved = 0u32;
            while !stop.load(Ordering::Relaxed) {
                let host = now_ns();
                let (played, now_starved) = output.lock().ok().map_or((None, 0), |output| {
                    output.as_ref().map_or((None, 0), |output| {
                        (output.played_seconds(), output.starved())
                    })
                });
                if now_starved > starved {
                    starved = now_starved;
                    send(&out, &json!({ "event": "waiting", "starved": starved }));
                }
                if let Some(played) = played {
                    anchor.store(
                        host.saturating_sub((played * 1e9) as u64),
                        Ordering::Relaxed,
                    );
                }
                let index = host.saturating_sub(anchor.load(Ordering::Relaxed)) as f64 / step;
                let Some(frame) = course.frame(index as u64) else {
                    send(
                        &out,
                        &json!({ "event": "ended", "frame": length.saturating_sub(1) }),
                    );
                    return;
                };
                let seconds = (frame as f64 + index.fract()) * f64::from(den) / f64::from(num);
                send(
                    &out,
                    &json!({ "event": "clock", "frame": frame, "seconds": seconds, "host_time": host, "rate": rate, "playing": true }),
                );
                std::thread::sleep(CLOCK_TICK);
            }
        })
    };
    threads.push(clock);
    Player {
        stop,
        threads,
        course,
        anchor,
        rate,
        step,
        output,
    }
}

fn pause(state: &mut State, out: &Mutex<dyn Write + Send>) {
    if let Some(player) = state.player.take() {
        state.playhead = player.position(state.shared.timeline.length);
        player.halt();
        let (num, den) = state.shared.timeline.rate;
        send(
            out,
            &json!({ "event": "clock", "frame": state.playhead, "seconds": state.playhead as f64 * f64::from(den) / f64::from(num), "host_time": now_ns(), "rate": 0.0, "playing": false }),
        );
    }
}

fn handle(
    state: &mut Option<State>,
    root: &Path,
    out: &Arc<Mutex<dyn Write + Send>>,
    command: &str,
    fields: &Map<String, Value>,
) -> Result<Value> {
    if command == "open" {
        if let Some(mut old) = state.take() {
            pause(&mut old, out);
        }
        let audio = match fields
            .get("audio")
            .and_then(|audio| audio.get("device"))
            .and_then(Value::as_str)
        {
            Some("none") => false,
            None | Some("default") => {
                if cfg!(not(target_os = "macos")) {
                    return Err(crate::spec::unsupported(format!(
                        "audio output is not available on {}; open with `audio.device` none",
                        std::env::consts::OS
                    )));
                }
                true
            }
            Some(other) => {
                return Err(crate::spec::unsupported(format!(
                    "the audio device {other:?} is not available; use default or none"
                )));
            }
        };
        let max = preview_size(fields)?;
        let full = plan_of(fields)?.resolve()?;
        let shared = open_media(&full, max)?;
        let slot_bytes = HEADER + (max.0 * max.1 * 4) as u64;
        let ring = Arc::new(Ring::create(root, slot_bytes)?);
        let reply = json!({
            "frames": full.length,
            "fps": { "num": full.rate.0, "den": full.rate.1 },
            "width": shared.timeline.width,
            "height": shared.timeline.height,
            "ring": { "path": ring.path, "slots": SLOTS, "slot_bytes": slot_bytes, "header_bytes": HEADER },
        });
        *state = Some(State {
            full,
            shared,
            max,
            ring,
            playhead: 0,
            looped: None,
            player: None,
            audio,
            gain: 1.0,
            refine: None,
            cache: Cache::default(),
        });
        return Ok(reply);
    }
    let Some(session) = state.as_mut() else {
        return Err(invalid("open a plan first"));
    };
    let length = session.shared.timeline.length;
    match command {
        "update" => {
            let full = plan_of(fields)?.resolve()?;
            let changed = changed_ranges(&session.full, &full);
            let shared = open_media(&full, session.max)?;
            let playing = session.player.as_ref().map(|player| player.rate);
            pause(session, out);
            let length = full.length;
            session.cache.keep(|frame| {
                frame < length
                    && changed
                        .iter()
                        .all(|[first, last]| frame < *first || frame > *last)
            });
            session.full = full;
            session.shared = shared;
            session.playhead = session.playhead.min(session.full.length.saturating_sub(1));
            if let Some(rate) = playing {
                let player = start(session, out, session.playhead, rate);
                session.player = Some(player);
            }
            Ok(json!({ "frames": session.full.length, "changed": changed }))
        }
        "seek" => {
            let frame = frame_of(fields, length)?;
            let exact = fields.get("exact").and_then(Value::as_bool).unwrap_or(true);
            let playing = session.player.as_ref().map(|player| player.rate);
            pause(session, out);
            session.playhead = frame;
            if let Some(rate) = playing {
                let player = start(session, out, frame, rate);
                session.player = Some(player);
                return Ok(json!({ "frame": frame }));
            }
            let exact = show(session, out, frame, exact)?;
            if !exact {
                session.refine = Some(frame);
            }
            Ok(json!({ "frame": frame, "exact": exact }))
        }
        "play" => {
            let rate = number(fields, "rate").unwrap_or(1.0);
            if !(0.25..=4.0).contains(&rate) {
                return Err(invalid("`rate` must be from 0.25 to 4"));
            }
            let from = match fields.get("from") {
                Some(value) => value
                    .as_u64()
                    .filter(|frame| *frame < length)
                    .ok_or_else(|| invalid("`from` must be a frame inside the timeline"))?,
                None => session.playhead,
            };
            pause(session, out);
            let player = start(session, out, from, rate);
            session.player = Some(player);
            Ok(json!({ "frame": from }))
        }
        "pause" => {
            pause(session, out);
            Ok(json!({ "frame": session.playhead }))
        }
        "loop" => {
            session.looped = match fields.get("range") {
                Some(Value::Array(range)) => {
                    let first = range.first().and_then(Value::as_u64);
                    let last = range.get(1).and_then(Value::as_u64);
                    match (first, last) {
                        (Some(first), Some(last)) if first < last && last <= length => {
                            Some((first, last))
                        }
                        _ => {
                            return Err(invalid(
                                "`range` must be [first, last] inside the timeline",
                            ));
                        }
                    }
                }
                _ => None,
            };
            Ok(json!({}))
        }
        "volume" => {
            let gain = number(fields, "gain_db").unwrap_or(0.0);
            if !(-60.0..=12.0).contains(&gain) {
                return Err(invalid("`gain_db` must be from -60 to 12"));
            }
            let mute = fields.get("mute").and_then(Value::as_bool).unwrap_or(false);
            session.gain = if mute {
                0.0
            } else {
                10f64.powf(gain / 20.0) as f32
            };
            if let Some(player) = session.player.as_ref() {
                player.set_gain(session.gain);
            }
            Ok(json!({}))
        }
        "still" => {
            let frame = frame_of(fields, length)?;
            let side = |key: &str| -> Result<usize> {
                fields
                    .get(key)
                    .and_then(Value::as_u64)
                    .map(|value| value as usize)
                    .filter(|value| (16..=SIDE_LIMIT).contains(value))
                    .ok_or_else(|| invalid(format!("`{key}` must be from 16 to {SIDE_LIMIT}")))
            };
            let (width, height) = (side("width")?, side("height")?);
            if fields
                .get("format")
                .and_then(Value::as_str)
                .is_some_and(|format| format != "png")
            {
                return Err(invalid("`format` must be png"));
            }
            let output = fields
                .get("output")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .ok_or_else(|| invalid("`output` must be the PNG file to write"))?;
            let timeline = session.full.fitted((width, height));
            let media = Media::open(&timeline, Some(&[frame]))?;
            let mut written = false;
            render_images(&timeline, &media, &[frame], &mut |_, image| {
                crate::tools::image::save_png(&image, &output)?;
                written = true;
                Ok(())
            })?;
            if !written {
                return Err(anyhow!("internal error: no frame was rendered"));
            }
            Ok(json!({ "path": output }))
        }
        "close" => {
            pause(session, out);
            *state = None;
            Ok(json!({}))
        }
        other => Err(invalid(format!("no command called `{other}`"))),
    }
}

type Current = Arc<Mutex<Option<Arc<Ring>>>>;

fn release(current: &Current, out: &Mutex<dyn Write + Send>, message: &Value) {
    let slot = message
        .get("slot")
        .and_then(Value::as_u64)
        .filter(|slot| (*slot as usize) < SLOTS);
    let ring = current.lock().ok().and_then(|ring| ring.clone());
    match (slot, ring) {
        (Some(slot), Some(ring)) => ring.release(slot as usize),
        (None, _) => send(
            out,
            &json!({ "id": message.get("id"), "error": failure(&invalid(format!("`slot` must be from 0 to {}", SLOTS - 1))) }),
        ),
        (Some(_), None) => send(
            out,
            &json!({ "id": message.get("id"), "error": failure(&invalid("open a plan first")) }),
        ),
    }
}

fn reader<Input: BufRead>(
    input: impl FnOnce() -> Input + Send + 'static,
    current: Current,
    out: Arc<Mutex<dyn Write + Send>>,
) -> Receiver<Result<Value>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in input().lines() {
            let parsed = line.map_err(anyhow::Error::from).and_then(|line| {
                serde_json::from_str::<Value>(&line)
                    .map_err(|error| invalid(format!("not a JSON command: {error}")))
            });
            if let Ok(message) = &parsed
                && message.get("command").and_then(Value::as_str) == Some("release")
            {
                release(&current, &out, message);
                continue;
            }
            if tx.send(parsed).is_err() {
                return;
            }
        }
    });
    rx
}

fn refine(state: Option<&mut State>, out: &Arc<Mutex<dyn Write + Send>>) {
    let Some(session) = state else {
        return;
    };
    let Some(frame) = session.refine.take() else {
        return;
    };
    if session.player.is_some() || session.playhead != frame {
        return;
    }
    if let Err(error) = show(session, out, frame, true) {
        send(out, &json!({ "event": "error", "error": failure(&error) }));
    }
}

pub(super) fn session<Input: BufRead>(
    input: impl FnOnce() -> Input + Send + 'static,
    out: &Arc<Mutex<dyn Write + Send>>,
    root: &Path,
) {
    send(
        out,
        &json!({ "event": "hello", "protocol": PROTOCOL, "kimoyo": env!("CARGO_PKG_VERSION"), "capabilities": ["open", "update", "seek", "play", "pause", "loop", "volume", "still", "release", "close"] }),
    );
    let current: Current = Arc::new(Mutex::new(None));
    let commands = reader(input, Arc::clone(&current), Arc::clone(out));
    let mut pending: VecDeque<Result<Value>> = VecDeque::new();
    let mut state: Option<State> = None;
    loop {
        let next = if let Some(next) = pending.pop_front() {
            next
        } else {
            let waiting = state.as_ref().is_some_and(|state| state.refine.is_some());
            let received = if waiting {
                commands.recv_timeout(REFINE_AFTER)
            } else {
                commands.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match received {
                Ok(next) => next,
                Err(RecvTimeoutError::Timeout) => {
                    refine(state.as_mut(), out);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        };
        let message = match next {
            Ok(message) => message,
            Err(error) => {
                send(out, &json!({ "id": Value::Null, "error": failure(&error) }));
                continue;
            }
        };
        let id = message.get("id").cloned().unwrap_or(Value::Null);
        let command = message
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if !matches!(command.as_str(), "volume" | "loop")
            && let Some(state) = state.as_mut()
        {
            state.refine = None;
        }
        if command == "seek" {
            while let Ok(later) = commands.try_recv() {
                pending.push_back(later);
            }
            let next_is_seek = pending
                .front()
                .and_then(|front| front.as_ref().ok())
                .and_then(|front| front.get("command"))
                .and_then(Value::as_str)
                == Some("seek");
            if next_is_seek {
                send(out, &json!({ "id": id, "ok": true, "superseded": true }));
                continue;
            }
        }
        let fields = message.as_object().cloned().unwrap_or_default();
        let outcome = handle(&mut state, root, out, &command, &fields);
        if let Ok(mut ring) = current.lock() {
            *ring = state.as_ref().map(|state| Arc::clone(&state.ring));
        }
        match outcome {
            Ok(Value::Null) => {}
            Ok(Value::Object(mut reply)) => {
                reply.insert("id".to_owned(), id);
                reply.insert("ok".to_owned(), Value::Bool(true));
                send(out, &Value::Object(reply));
            }
            Ok(other) => send(out, &json!({ "id": id, "ok": true, "result": other })),
            Err(error) => send(out, &json!({ "id": id, "error": failure(&error) })),
        }
        if command == "close" {
            break;
        }
    }
    if let Some(mut session) = state.take() {
        pause(&mut session, out);
    }
    if let Ok(mut ring) = current.lock() {
        *ring = None;
    }
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
