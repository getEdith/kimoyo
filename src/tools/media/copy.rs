use std::fs::{self, File};
use std::io::{BufWriter, Write as _};
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};

use super::avi;
use super::common::seconds;
use super::decode::Packets;
use super::lossy::{M4aTrack, mux_m4a};
use super::mp4::{self, Sample};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyAs {
    Mp3,
    Opus,
    M4a,
}

impl CopyAs {
    pub fn for_format(format: &str) -> Option<Self> {
        match format {
            "mp3" => Some(Self::Mp3),
            "opus" => Some(Self::Opus),
            "m4a" | "aac" => Some(Self::M4a),
            _ => None,
        }
    }

    pub const fn ext(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Opus => "opus",
            Self::M4a => "m4a",
        }
    }

    const fn codec(self) -> &'static str {
        match self {
            Self::Mp3 => "MP3",
            Self::Opus => "Opus",
            Self::M4a => "AAC",
        }
    }
}

fn opus_head(bytes: &[u8]) -> Option<opus_pure::OpusHead> {
    if bytes.len() < 19 || &bytes[..8] != b"OpusHead" {
        return None;
    }
    let channel_count = bytes[9];
    let mapping_family = bytes[18];
    let (stream_count, coupled_count, channel_mapping) = if mapping_family == 0 {
        (1, channel_count.saturating_sub(1), Vec::new())
    } else {
        let table = bytes.get(19..21 + usize::from(channel_count))?;
        (table[0], table[1], table[2..].to_vec())
    };
    Some(opus_pure::OpusHead {
        channel_count,
        pre_skip: u16::from_le_bytes([bytes[10], bytes[11]]),
        input_sample_rate: u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
        output_gain_q8: i16::from_le_bytes([bytes[16], bytes[17]]),
        mapping_family,
        stream_count,
        coupled_count,
        channel_mapping,
    })
}

pub fn copyable(packets: &Packets, kind: CopyAs) -> bool {
    if packets.codec() != Some(kind.codec()) {
        return false;
    }
    match kind {
        CopyAs::Mp3 => true,
        CopyAs::Opus => packets
            .params
            .extra_data
            .as_deref()
            .and_then(opus_head)
            .is_some(),
        CopyAs::M4a => {
            packets.params.sample_rate.is_some()
                && packets
                    .params
                    .extra_data
                    .as_deref()
                    .is_some_and(|config| config.len() >= 2)
        }
    }
}

pub fn copy(mut packets: Packets, kind: CopyAs, input: &Path, target: &Path) -> Result<Value> {
    if let Some(parent) = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let rate = packets.params.sample_rate.unwrap_or(48_000).max(1);
    let result = match kind {
        CopyAs::Mp3 if avi::is_avi(input) => copy_avi_mp3(&mut packets, input, target),
        CopyAs::Mp3 => copy_mp3(&mut packets, target),
        CopyAs::Opus => copy_opus(&mut packets, target),
        CopyAs::M4a => copy_aac(&mut packets, target, rate),
    };
    let duration = match result {
        Ok(duration) => duration,
        Err(error) => {
            drop(fs::remove_file(target));
            return Err(error);
        }
    };
    Ok(json!({
        "codec": kind.codec(),
        "source_container": packets.container,
        "duration": seconds(duration),
        "re_encoded": false,
    }))
}

fn create(target: &Path) -> Result<BufWriter<File>> {
    Ok(BufWriter::new(File::create(target).with_context(|| {
        format!("failed to create {}", target.display())
    })?))
}

fn copy_mp3(packets: &mut Packets, target: &Path) -> Result<f64> {
    let mut out = create(target)?;
    let mut ticks = 0u64;
    let tracker = crate::progress::Tracker::new(0, "packets");
    while let Some(packet) = packets.next()? {
        out.write_all(&packet.data)
            .context("failed to write MP3 data")?;
        ticks += packet.dur.get();
        tracker.advance(1)?;
    }
    out.flush().context("failed to write MP3 data")?;
    Ok(packets.seconds(ticks))
}

fn copy_avi_mp3(packets: &mut Packets, input: &Path, target: &Path) -> Result<f64> {
    let audio = avi::read(input)?;
    let file = File::open(input).with_context(|| format!("failed to open {}", input.display()))?;
    let mut source = avi::Segments::new(file, Vec::new(), &audio.parts);
    let mut out = create(target)?;
    std::io::copy(&mut source, &mut out).context("failed to write MP3 data")?;
    out.flush().context("failed to write MP3 data")?;
    let mut ticks = 0u64;
    while let Some(packet) = packets.next()? {
        ticks += packet.dur.get();
    }
    Ok(packets.seconds(ticks))
}

fn copy_opus(packets: &mut Packets, target: &Path) -> Result<f64> {
    let head = packets
        .params
        .extra_data
        .as_deref()
        .and_then(opus_head)
        .ok_or_else(|| anyhow!("the Opus track has no OpusHead"))?;
    let pre_skip = u64::from(head.pre_skip);
    let mut writer = opus_pure::OggOpusWriter::new(create(target)?, head)
        .map_err(|error| anyhow!("failed to write Ogg Opus: {error}"))?;
    let tracker = crate::progress::Tracker::new(0, "packets");
    while let Some(packet) = packets.next()? {
        writer
            .write_packet(&packet.data)
            .map_err(|error| anyhow!("failed to write Ogg Opus: {error}"))?;
        tracker.advance(1)?;
    }
    let total = u64::try_from(writer.granule()).unwrap_or(0);
    let mut file = writer
        .finish()
        .map_err(|error| anyhow!("failed to write Ogg Opus: {error}"))?;
    file.flush().context("failed to write Ogg Opus")?;
    Ok(total.saturating_sub(pre_skip) as f64 / 48_000.0)
}

fn copy_aac(packets: &mut Packets, target: &Path, rate: u32) -> Result<f64> {
    let data_path = target.with_extension("kimoyo-aac.tmp");
    let result = (|| -> Result<f64> {
        let mut data = create(&data_path)?;
        let mut samples = Vec::new();
        let mut offset = 0u64;
        let mut frames = 0u64;
        let tracker = crate::progress::Tracker::new(0, "packets");
        while let Some(packet) = packets.next()? {
            data.write_all(&packet.data)
                .context("failed to write AAC data")?;
            let size = u32::try_from(packet.data.len()).context("an AAC frame is too large")?;
            let duration = 1_024;
            samples.push(Sample {
                offset: mp4::from_source(0, offset),
                size,
                duration,
                cts: 0,
                sync: true,
            });
            offset += u64::from(size);
            frames += u64::from(duration);
            tracker.advance(1)?;
        }
        data.flush().context("failed to write AAC data")?;
        drop(data);
        let channels = packets
            .params
            .channels
            .as_ref()
            .map_or(2, symphonia::core::audio::Channels::count) as u16;
        let kbps = (offset * 8 * u64::from(rate))
            .checked_div(frames * 1000)
            .unwrap_or(0) as u32;
        let config = packets.params.extra_data.clone().unwrap_or_default();
        mux_m4a(
            &data_path,
            target,
            M4aTrack {
                samples,
                rate,
                channels,
                kbps,
                config: &config,
                edit: packets.delay.filter(|delay| *delay > 0).map(|delay| {
                    let trimmed = u64::from(delay) + u64::from(packets.padding.unwrap_or(0));
                    (frames.saturating_sub(trimmed), i64::from(delay))
                }),
            },
        )?;
        Ok(frames as f64 / f64::from(rate))
    })();
    drop(fs::remove_file(&data_path));
    result
}
