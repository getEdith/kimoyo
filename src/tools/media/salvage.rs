use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result};
use oxideav_aac::ics_body::IcsBody;
use oxideav_aac::ics_info::IcsInfo;
use oxideav_aac::raw_data_block::{Element, IdSynEle, Walker};
use oxideav_aac::spectral_data::SpectralData;
use oxideav_core::bits::BitReader;

use super::mp4::{self, Edit, Movie, Sample, Track};
use super::synth::{self, Entry, Spec, Timed};
use crate::spec::unsupported;

const WINDOW: usize = 1 << 22;
const RESYNC_LIMIT: u64 = 1 << 24;
const HEAD: usize = 48;
const AAC_FRAME: u32 = 1024;
const FALLBACK_RATE: u32 = 30;
const TRIAL_PICTURES: usize = 8;
const AAC_TAIL: u64 = 2048;
const ASSUMED_FS_INDEX: u8 = 3;
const DETECT_SPAN: usize = 1 << 22;

pub struct Salvage {
    pub movie: Movie,
    pub tail_bytes: u64,
    pub skipped_bytes: u64,
    pub assumed_rate: Option<u32>,
}

struct Window {
    file: File,
    size: u64,
    start: u64,
    data: Vec<u8>,
}

impl Window {
    fn bytes(&mut self, at: u64, len: usize) -> Option<&[u8]> {
        let end = at.checked_add(len as u64)?;
        if end > self.size {
            return None;
        }
        if at < self.start || end > self.start + self.data.len() as u64 {
            let want = len.max(WINDOW).min((self.size - at) as usize);
            self.data.resize(want, 0);
            self.file.seek(SeekFrom::Start(at)).ok()?;
            self.file.read_exact(&mut self.data).ok()?;
            self.start = at;
        }
        let from = (at - self.start) as usize;
        self.data.get(from..from + len)
    }

    fn head(&mut self, at: u64, len: usize) -> &[u8] {
        let len = len.min((self.size.saturating_sub(at)) as usize);
        self.bytes(at, len).unwrap_or(&[])
    }
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Option<u32> {
        let byte = *self.data.get(self.at / 8)?;
        let value = (byte >> (7 - self.at % 8)) & 1;
        self.at += 1;
        Some(u32::from(value))
    }

    fn bits(&mut self, count: u32) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..count {
            value = (value << 1) | self.bit()?;
        }
        Some(value)
    }

    fn golomb(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1u32 << zeros) - 1 + self.bits(zeros)?)
    }

    fn skip(&mut self, count: usize) {
        self.at += count;
    }
}

fn unescape(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut zeros = 0;
    for &byte in data {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    out
}

#[derive(Clone, Copy, Default)]
struct PocRules {
    h264_type: u32,
    log2_frame_num: u32,
    log2_poc_lsb: u32,
    frame_mbs_only: bool,
    separate_planes: bool,
    hevc_output_flag: bool,
    hevc_extra_bits: u32,
    width: u32,
    height: u32,
}

fn h264_rules(sps: &[u8]) -> Option<PocRules> {
    let rbsp = unescape(sps.get(1..)?);
    let parsed = super::h264_decoder::sps::parse_sps(&rbsp).ok()?;
    Some(PocRules {
        h264_type: parsed.pic_order_cnt_type,
        log2_frame_num: parsed.log2_max_frame_num_minus4 + 4,
        log2_poc_lsb: parsed.log2_max_pic_order_cnt_lsb_minus4 + 4,
        frame_mbs_only: parsed.frame_mbs_only_flag,
        separate_planes: parsed.separate_colour_plane_flag,
        ..PocRules::default()
    })
}

fn hevc_rules(sps: &[u8], pps: &[u8]) -> Option<PocRules> {
    let sps = unescape(sps.get(2..)?);
    let mut bits = Bits { data: &sps, at: 0 };
    bits.bits(4)?;
    let sub_layers = bits.bits(3)? as usize;
    bits.bit()?;
    bits.skip(88);
    bits.bits(8)?;
    let mut present = Vec::with_capacity(sub_layers);
    for _ in 0..sub_layers {
        present.push((bits.bit()?, bits.bit()?));
    }
    if sub_layers > 0 {
        bits.skip(2 * (8 - sub_layers));
    }
    for (profile, level) in present {
        if profile == 1 {
            bits.skip(88);
        }
        if level == 1 {
            bits.skip(8);
        }
    }
    bits.golomb()?;
    let chroma = bits.golomb()?;
    let separate_planes = chroma == 3 && bits.bit()? == 1;
    let width = bits.golomb()?;
    let height = bits.golomb()?;
    let mut crop = [0u32; 4];
    if bits.bit()? == 1 {
        for value in &mut crop {
            *value = bits.golomb()?;
        }
    }
    let (sub_x, sub_y) = match chroma {
        1 => (2, 2),
        2 => (2, 1),
        _ => (1, 1),
    };
    let width = width.saturating_sub(sub_x * (crop[0] + crop[1]));
    let height = height.saturating_sub(sub_y * (crop[2] + crop[3]));
    bits.golomb()?;
    bits.golomb()?;
    let log2_poc_lsb = bits.golomb()? + 4;
    let pps = unescape(pps.get(2..)?);
    let mut bits = Bits { data: &pps, at: 0 };
    bits.golomb()?;
    bits.golomb()?;
    bits.bit()?;
    let hevc_output_flag = bits.bit()? == 1;
    let hevc_extra_bits = bits.bits(3)?;
    Some(PocRules {
        log2_poc_lsb,
        separate_planes,
        hevc_output_flag,
        hevc_extra_bits,
        width,
        height,
        ..PocRules::default()
    })
}

fn h264_poc_lsb(rules: &PocRules, nal: &[u8]) -> Option<u32> {
    if rules.h264_type != 0 {
        return None;
    }
    let idr = nal.first()? & 0x1f == 5;
    let body = unescape(nal.get(1..)?);
    let mut bits = Bits { data: &body, at: 0 };
    bits.golomb()?;
    bits.golomb()?;
    bits.golomb()?;
    if rules.separate_planes {
        bits.bits(2)?;
    }
    bits.bits(rules.log2_frame_num)?;
    if !rules.frame_mbs_only && bits.bit()? == 1 {
        bits.bit()?;
    }
    if idr {
        bits.golomb()?;
    }
    bits.bits(rules.log2_poc_lsb)
}

fn hevc_poc_lsb(rules: &PocRules, nal: &[u8]) -> Option<u32> {
    let kind = (nal.first()? >> 1) & 0x3f;
    if matches!(kind, 19 | 20) {
        return Some(0);
    }
    let body = unescape(nal.get(2..)?);
    let mut bits = Bits { data: &body, at: 0 };
    if bits.bit()? == 0 {
        return None;
    }
    if (16..=23).contains(&kind) {
        bits.bit()?;
    }
    bits.golomb()?;
    bits.bits(rules.hevc_extra_bits)?;
    bits.golomb()?;
    if rules.hevc_output_flag {
        bits.bit()?;
    }
    if rules.separate_planes {
        bits.bits(2)?;
    }
    bits.bits(rules.log2_poc_lsb)
}

struct VideoUnit {
    len: u64,
    sync: bool,
    poc_lsb: Option<u32>,
    sets: Vec<(u8, Vec<u8>)>,
}

fn nal_kind(header: &[u8], hevc: bool) -> Option<u8> {
    if hevc {
        let (a, b) = (*header.first()?, *header.get(1)?);
        let kind = (a >> 1) & 0x3f;
        let layer = ((a & 1) << 5) | (b >> 3);
        let ok = a & 0x80 == 0
            && layer == 0
            && b & 7 != 0
            && (kind <= 9 || (16..=21).contains(&kind) || (32..=40).contains(&kind));
        ok.then_some(kind)
    } else {
        let byte = *header.first()?;
        let kind = byte & 0x1f;
        let ok = byte & 0x80 == 0 && matches!(kind, 1 | 5..=12);
        ok.then_some(kind)
    }
}

fn is_vcl(kind: u8, hevc: bool) -> bool {
    if hevc {
        kind <= 21 && !(10..=15).contains(&kind)
    } else {
        matches!(kind, 1 | 5)
    }
}

fn starts_picture(kind: u8, head: &[u8], hevc: bool) -> bool {
    if hevc {
        head.get(2).is_some_and(|byte| byte & 0x80 != 0)
    } else {
        let body = unescape(head.get(1..).unwrap_or_default());
        let mut bits = Bits { data: &body, at: 0 };
        kind == 5 || bits.golomb() == Some(0)
    }
}

fn opens_unit(kind: u8, hevc: bool) -> bool {
    if hevc {
        matches!(kind, 32..=35 | 39)
    } else {
        matches!(kind, 6..=9)
    }
}

fn first_nal_ok(window: &mut Window, at: u64, end: u64, hevc: bool) -> bool {
    let head = window.head(at, 6).to_vec();
    if head.len() < 6 {
        return false;
    }
    let length = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
    length >= 2 && at + 4 + length <= end && nal_kind(&head[4..], hevc).is_some()
}

fn cut_off(window: &mut Window, at: u64, end: u64, hevc: bool, audio: bool) -> bool {
    if end.saturating_sub(at) < 6 {
        return true;
    }
    let first = window.head(at, 1).first().copied().unwrap_or(0);
    let mut position = at;
    loop {
        let head = window.head(position, 6).to_vec();
        if head.len() < 6 {
            return position > at;
        }
        let length = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
        if !(2..1 << 26).contains(&length) || nal_kind(&head[4..], hevc).is_none() {
            break;
        }
        if position + 4 + length > end {
            return true;
        }
        position += 4 + length;
    }
    audio && end - at < AAC_TAIL && matches!(first >> 5, 0 | 1 | 3)
}

fn video_unit(window: &mut Window, at: u64, end: u64, video: &VideoSetup) -> Option<VideoUnit> {
    let hevc = video.hevc;
    let mut position = at;
    let mut seen_picture = false;
    let mut unit = VideoUnit {
        len: 0,
        sync: false,
        poc_lsb: None,
        sets: Vec::new(),
    };
    loop {
        let head = window.head(position, 4 + HEAD).to_vec();
        if head.len() < 6 {
            break;
        }
        let length = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
        if length < 2 || position + 4 + length > end {
            break;
        }
        let Some(kind) = nal_kind(&head[4..], hevc) else {
            break;
        };
        let nal_head = &head[4..];
        let vcl = is_vcl(kind, hevc);
        if seen_picture && (opens_unit(kind, hevc) || (vcl && starts_picture(kind, nal_head, hevc)))
        {
            break;
        }
        if vcl && !seen_picture {
            unit.sync = if hevc {
                (16..=23).contains(&kind)
            } else {
                kind == 5
            };
            unit.poc_lsb = if hevc {
                hevc_poc_lsb(&video.rules, nal_head)
            } else {
                h264_poc_lsb(&video.rules, nal_head)
            };
            seen_picture = true;
        }
        let parameter = if hevc {
            (32..=34).contains(&kind)
        } else {
            matches!(kind, 7 | 8)
        };
        if parameter && length < 4096 {
            if let Some(bytes) = window.bytes(position + 4, length as usize) {
                unit.sets.push((kind, bytes.to_vec()));
            }
        }
        position += 4 + length;
    }
    seen_picture.then(|| {
        unit.len = position - at;
        unit
    })
}

fn aac_length(data: &[u8], fs_index: u8) -> Option<usize> {
    let mut reader = BitReader::new(data);
    let mut channels = false;
    loop {
        let element = Walker::new(&mut reader).next_element().ok()??;
        channels |= matches!(element, Element::ChannelElement { .. });
        match element {
            Element::End => break,
            Element::ChannelElement { kind, .. } => match kind {
                IdSynEle::Sce | IdSynEle::Lfe => {
                    let body = IcsBody::parse(&mut reader, 2, fs_index, false).ok()?;
                    let info = body.ics_info.as_ref()?;
                    SpectralData::parse(&mut reader, info, &body.section_data, fs_index).ok()?;
                }
                IdSynEle::Cpe => {
                    if reader.read_bit().ok()? {
                        let info = IcsInfo::parse(&mut reader, 2, fs_index, true).ok()?;
                        if reader.read_u32(2).ok()? == 1 {
                            for _ in 0..u32::from(info.num_window_groups) * u32::from(info.max_sfb)
                            {
                                reader.read_bit().ok()?;
                            }
                        }
                        for _ in 0..2 {
                            let body =
                                IcsBody::parse_with_ics_info(&mut reader, &info, 2, false).ok()?;
                            SpectralData::parse(&mut reader, &info, &body.section_data, fs_index)
                                .ok()?;
                        }
                    } else {
                        for _ in 0..2 {
                            let body = IcsBody::parse(&mut reader, 2, fs_index, false).ok()?;
                            let info = body.ics_info.as_ref()?;
                            SpectralData::parse(&mut reader, info, &body.section_data, fs_index)
                                .ok()?;
                        }
                    }
                }
                _ => return None,
            },
            _ => {}
        }
    }
    let length = reader.bit_position().div_ceil(8) as usize;
    (channels && length > 0).then_some(length)
}

struct VideoSetup {
    hevc: bool,
    rules: PocRules,
    template: Option<Track>,
}

struct AudioSetup {
    fs_index: u8,
    rate: u32,
    template: Option<Track>,
    channels: u16,
    config: Vec<u8>,
}

fn sample_rate_of(fs_index: u8) -> u32 {
    [
        96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025,
        8_000, 7_350,
    ]
    .get(usize::from(fs_index))
    .copied()
    .unwrap_or(48_000)
}

fn parameter_sets(record: &[u8], hevc: bool) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    if hevc {
        if let Some(config) = super::codecs::hevc_config(record) {
            for nal in config.nals {
                if let Some(kind) = nal.first().map(|byte| (byte >> 1) & 0x3f) {
                    out.push((kind, nal));
                }
            }
        }
        return out;
    }
    let read = |at: usize, count: usize, out: &mut Vec<(u8, Vec<u8>)>| -> Option<usize> {
        let mut at = at;
        for _ in 0..count {
            let length = usize::from(u16::from_be_bytes([*record.get(at)?, *record.get(at + 1)?]));
            let nal = record.get(at + 2..at + 2 + length)?;
            out.push((nal.first()? & 0x1f, nal.to_vec()));
            at += 2 + length;
        }
        Some(at)
    };
    let Some(&sps_count) = record.get(5) else {
        return out;
    };
    let Some(at) = read(6, usize::from(sps_count & 0x1f), &mut out) else {
        return out;
    };
    if let Some(&pps_count) = record.get(at) {
        read(at + 1, usize::from(pps_count), &mut out);
    }
    out
}

fn rules_from(sets: &[(u8, Vec<u8>)], hevc: bool) -> Option<PocRules> {
    if hevc {
        let sps = sets.iter().find(|(kind, _)| *kind == 33)?;
        let pps = sets.iter().find(|(kind, _)| *kind == 34)?;
        hevc_rules(&sps.1, &pps.1)
    } else {
        let sps = sets.iter().find(|(kind, _)| *kind == 7)?;
        h264_rules(&sps.1)
    }
}

fn audio_config(config: &[u8]) -> Option<(u8, u16)> {
    let first = *config.first()?;
    let second = *config.get(1)?;
    let object = first >> 3;
    let fs_index = ((first & 7) << 1) | (second >> 7);
    let channels = u16::from((second >> 3) & 15);
    (object == 2 && fs_index < 13).then_some((fs_index, channels))
}

fn mdat_range(path: &Path) -> Result<(u64, u64, Option<Vec<u8>>)> {
    let mut file =
        File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata()?.len();
    let mut at = 0u64;
    let mut ftyp = None;
    while at + 8 <= size {
        let mut header = [0u8; 16];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut header[..8])?;
        let mut length = u64::from(u32::from_be_bytes([
            header[0], header[1], header[2], header[3],
        ]));
        let mut head = 8;
        if length == 1 {
            file.read_exact(&mut header[8..16])?;
            length = u64::from_be_bytes(header[8..16].try_into()?);
            head = 16;
        }
        let kind = [header[4], header[5], header[6], header[7]];
        if &kind == b"mdat" {
            let end = if length == 0 || at + length > size {
                size
            } else {
                at + length
            };
            return Ok((at + head, end, ftyp));
        }
        if length < head || at + length > size {
            break;
        }
        if &kind == b"ftyp" && length < 4096 {
            let mut bytes = vec![0u8; length as usize];
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut bytes)?;
            ftyp = Some(bytes);
        }
        at += length;
    }
    Err(unsupported(
        "the file has no media data (mdat) to recover; it is not a damaged MP4 or MOV recording",
    ))
}

struct Found {
    video: Vec<(u64, u64, bool, Option<u32>, u64)>,
    audio: Vec<(u64, u64)>,
    skipped: u64,
    tail: u64,
    sets: Vec<(u8, Vec<u8>)>,
}

fn scan(
    window: &mut Window,
    (start, end): (u64, u64),
    video: &mut VideoSetup,
    audio: Option<&AudioSetup>,
) -> Found {
    let mut found = Found {
        video: Vec::new(),
        audio: Vec::new(),
        skipped: 0,
        tail: 0,
        sets: Vec::new(),
    };
    let mut at = start;
    let audio_at = |window: &mut Window, at: u64| -> Option<usize> {
        let setup = audio?;
        let data = window.head(at, 8192).to_vec();
        aac_length(&data, setup.fs_index).filter(|length| *length <= data.len())
    };
    let followed = |window: &mut Window, next: u64, hevc: bool| {
        first_nal_ok(window, next, end, hevc) || audio_at(window, next).is_some()
    };
    let next_ok = |window: &mut Window, next: u64, hevc: bool| {
        next >= end
            || followed(window, next, hevc)
            || cut_off(window, next, end, hevc, audio.is_some())
    };
    while at < end {
        if let Some(unit) = video_unit(window, at, end, video) {
            if next_ok(window, at + unit.len, video.hevc) {
                if found.sets.is_empty() && !unit.sets.is_empty() {
                    found.sets.clone_from(&unit.sets);
                    if let Some(rules) = rules_from(&found.sets, video.hevc) {
                        video.rules = rules;
                    }
                }
                found.video.push((
                    at,
                    unit.len,
                    unit.sync,
                    unit.poc_lsb,
                    found.audio.len() as u64,
                ));
                at += unit.len;
                continue;
            }
        }
        let truncated_video = cut_off(window, at, end, video.hevc, false);
        if let Some(length) = audio_at(window, at) {
            let next = at + length as u64;
            let accepted = next <= end
                && if truncated_video {
                    followed(window, next, video.hevc)
                } else {
                    next_ok(window, next, video.hevc)
                };
            if accepted {
                found.audio.push((at, length as u64));
                at = next;
                continue;
            }
        }
        if truncated_video {
            found.tail = end - at;
            break;
        }
        let limit = (at + RESYNC_LIMIT).min(end);
        let mut probe = at + 1;
        let mut resumed = false;
        while probe < limit {
            if (first_nal_ok(window, probe, end, video.hevc)
                && video_unit(window, probe, end, video)
                    .is_some_and(|unit| followed(window, probe + unit.len, video.hevc)))
                || audio_at(window, probe)
                    .is_some_and(|length| followed(window, probe + length as u64, video.hevc))
            {
                resumed = true;
                break;
            }
            probe += 1;
        }
        if !resumed {
            found.tail = end - at;
            break;
        }
        found.skipped += probe - at;
        at = probe;
    }
    found
}

fn display_times(
    found: &Found,
    rules: &PocRules,
    video_scale: u32,
    audio_rate: Option<u32>,
    fallback: f64,
    grid: i64,
) -> Vec<i64> {
    let count = found.video.len();
    let mut slots = vec![0f64; count];
    let audio_time = |frames: u64| -> f64 {
        audio_rate.map_or(0.0, |rate| {
            (frames * u64::from(AAC_FRAME)) as f64 / f64::from(rate)
        })
    };
    let starts: Vec<usize> = (0..count)
        .filter(|index| *index == 0 || found.video[*index].2)
        .collect();
    for (position, &start) in starts.iter().enumerate() {
        let end = starts.get(position + 1).copied().unwrap_or(count);
        let begin = if audio_rate.is_some() {
            audio_time(found.video[start].4)
        } else {
            start as f64 / fallback
        };
        let observed = if audio_rate.is_some() && start > 0 && begin > 0.25 {
            start as f64 / begin
        } else {
            fallback
        };
        let finish = match found.video.get(end) {
            Some(next) if audio_rate.is_some() => audio_time(next.4),
            _ => begin + (end - start) as f64 / observed,
        };
        let step = ((finish - begin) / (end - start) as f64).max(1e-4);
        for (offset, slot) in slots[start..end].iter_mut().enumerate() {
            *slot = begin + step * offset as f64;
        }
    }
    let mut times = vec![0i64; count];
    let mut shown = Vec::with_capacity(count);
    let mut group = 0;
    while group < count {
        let mut group_end = group + 1;
        while group_end < count && !found.video[group_end].2 {
            group_end += 1;
        }
        let mut order: Vec<usize> = (group..group_end).collect();
        if found.video[group..group_end]
            .iter()
            .all(|unit| unit.3.is_some())
        {
            let range = 1i64 << rules.log2_poc_lsb.clamp(4, 16);
            let (mut msb, mut last_lsb) = (0i64, None::<i64>);
            let mut pocs = Vec::with_capacity(group_end - group);
            for unit in &found.video[group..group_end] {
                let lsb = i64::from(unit.3.unwrap_or(0));
                if let Some(last) = last_lsb {
                    if lsb < last && last - lsb >= range / 2 {
                        msb += range;
                    } else if lsb > last && lsb - last > range / 2 {
                        msb -= range;
                    }
                }
                pocs.push(msb + lsb);
                last_lsb = Some(lsb);
            }
            order.sort_by_key(|position| pocs[position - group]);
        }
        let mut sorted_slots: Vec<f64> = slots[group..group_end].to_vec();
        sorted_slots.sort_by(f64::total_cmp);
        for (rank, position) in order.iter().enumerate() {
            let ticks = sorted_slots[rank] * f64::from(video_scale) / grid as f64;
            times[*position] = ticks.round() as i64 * grid;
            shown.push(*position);
        }
        group = group_end;
    }
    let mut last = i64::MIN;
    for position in shown {
        times[position] = times[position].max(last.saturating_add(grid));
        last = times[position];
    }
    times
}

fn frame_grid(template: Option<&Track>) -> i64 {
    let mut counts = std::collections::BTreeMap::<u32, usize>::new();
    for sample in template.map_or(&[][..], |track| &track.samples) {
        if sample.duration > 0 {
            *counts.entry(sample.duration).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(duration, count)| (*count, std::cmp::Reverse(*duration)))
        .map_or(1, |(duration, _)| i64::from(duration))
}

fn trial_decode(window: &mut Window, found: &Found, sets: &[(u8, Vec<u8>)], hevc: bool) -> bool {
    let Some(first) = found.video.iter().position(|unit| unit.2) else {
        return false;
    };
    let units: Vec<Vec<u8>> = found.video[first..]
        .iter()
        .take(TRIAL_PICTURES)
        .filter_map(|(offset, length, ..)| {
            window.bytes(*offset, *length as usize).map(<[u8]>::to_vec)
        })
        .collect();
    let find = |kind: u8| set_of(sets, kind);
    if hevc {
        let Some(config) = super::codecs::hvcc_record(&find(32), &find(33), &find(34))
            .and_then(|record| super::codecs::hevc_config(&record))
        else {
            return false;
        };
        let Ok(mut decoder) = super::codecs::Hevc::new(&config, super::wide_picture::Depth::Eight)
        else {
            return false;
        };
        return units
            .iter()
            .enumerate()
            .all(|(index, unit)| decoder.feed(unit, index).is_ok());
    }
    let mut decoder = super::h264_decoder::decoder::OrderedDecoder::<usize>::new();
    let annex_b = |nals: &mut dyn Iterator<Item = &[u8]>| -> Vec<u8> {
        nals.flat_map(|nal| [&[0, 0, 0, 1][..], nal].concat())
            .collect()
    };
    let setup = annex_b(&mut [find(7), find(8)].iter().map(Vec::as_slice));
    for nal in super::h264_decoder::nal::parse_annex_b(&setup) {
        if decoder.decode_nal_with_meta(&nal, usize::MAX).is_err() {
            return false;
        }
    }
    for (index, unit) in units.iter().enumerate() {
        let mut nals = Vec::new();
        let mut at = 0;
        while at + 4 <= unit.len() {
            let length =
                u32::from_be_bytes([unit[at], unit[at + 1], unit[at + 2], unit[at + 3]]) as usize;
            let Some(nal) = unit.get(at + 4..at + 4 + length) else {
                return false;
            };
            nals.push(nal);
            at += 4 + length;
        }
        let framed = annex_b(&mut nals.into_iter());
        for nal in super::h264_decoder::nal::parse_annex_b(&framed) {
            if decoder.decode_nal_with_meta(&nal, index).is_err() {
                return false;
            }
        }
    }
    decoder.incomplete_pictures() == 0
}

fn in_band_codec(window: &mut Window, start: u64) -> Option<bool> {
    let data = window.head(start, DETECT_SPAN).to_vec();
    let length_at = |at: usize| -> Option<usize> {
        let bytes = data.get(at..at + 4)?;
        let length = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        (4..=1024).contains(&length).then_some(length)
    };
    for at in 0..data.len().saturating_sub(12) {
        let Some(length) = length_at(at) else {
            continue;
        };
        let next = at + 4 + length;
        if length_at(next).is_none() || next + 6 > data.len() {
            continue;
        }
        let (this, that) = (&data[at + 4..at + 6], &data[next + 4..next + 6]);
        if this == [0x40, 0x01] && that == [0x42, 0x01] {
            return Some(true);
        }
        if this[0] & 0x9f == 0x07 && that[0] & 0x9f == 0x08 {
            return Some(false);
        }
    }
    None
}

pub fn rebuild(path: &Path, reference: Option<&Movie>) -> Result<Salvage> {
    let (start, end, ftyp) = mdat_range(path)?;
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata()?.len();
    let mut window = Window {
        file,
        size,
        start: 0,
        data: Vec::new(),
    };
    let reference_video =
        reference.and_then(|movie| movie.tracks.iter().find(|track| track.is_video()));
    let reference_audio =
        reference.and_then(|movie| movie.tracks.iter().find(|track| track.is_audio()));
    let hevc = match reference_video.map(|track| track.codec) {
        Some(codec) if matches!(&codec, b"hvc1" | b"hev1") => true,
        Some(codec) if matches!(&codec, b"avc1" | b"avc3") => false,
        Some(codec) => {
            return Err(unsupported(format!(
                "the reference's video is {}; video-repair rebuilds H.264 and HEVC recordings",
                mp4::codec_name(codec)
            )));
        }
        None => in_band_codec(&mut window, start).unwrap_or_else(|| {
            let head = window.head(start, 6).to_vec();
            head.get(4..6)
                .is_some_and(|nal| nal_kind(nal, true).is_some() && nal_kind(nal, false).is_none())
        }),
    };
    let mut sets = reference_video
        .and_then(|track| super::h264::sample_config(track, if hevc { *b"hvcC" } else { *b"avcC" }))
        .map(|record| parameter_sets(&record, hevc))
        .unwrap_or_default();
    let mut video = VideoSetup {
        hevc,
        rules: rules_from(&sets, hevc).unwrap_or_default(),
        template: reference_video.cloned(),
    };
    let audio = match reference_audio {
        Some(track) => audio_from_reference(track),
        None if reference.is_none() => Some(AudioSetup {
            fs_index: ASSUMED_FS_INDEX,
            rate: sample_rate_of(ASSUMED_FS_INDEX),
            template: None,
            channels: 2,
            config: Vec::new(),
        }),
        None => None,
    };
    let found = scan(&mut window, (start, end), &mut video, audio.as_ref());
    if found.video.is_empty() {
        return Err(unsupported(
            "no H.264 or HEVC frames were found in the file's media data; it may be encrypted, empty, or use another codec",
        ));
    }
    if sets.is_empty() {
        sets.clone_from(&found.sets);
    }
    let needed: &[u8] = if hevc { &[32, 33, 34] } else { &[7, 8] };
    if !needed
        .iter()
        .all(|kind| sets.iter().any(|(found, _)| found == kind))
    {
        return Err(unsupported(
            "the recording keeps its codec settings only in the missing index; give `reference`, a good recording made with the same app, camera and settings",
        ));
    }
    if !trial_decode(&mut window, &found, &sets, hevc) {
        return Err(unsupported(if reference.is_some() {
            "the recording's frames do not decode with the reference's codec settings; give a reference made with the same app, camera, resolution and quality settings"
        } else {
            "the recording's frames do not decode with the codec settings found in it; give `reference`, a good recording made with the same app, camera and settings"
        }));
    }
    let audio = audio.filter(|_| !found.audio.is_empty());
    let mut tracks = vec![video_track(&found, &mut video, &sets, audio.as_ref())?];
    let mut assumed_rate = None;
    if let Some(mut setup) = audio {
        if setup.template.is_none() {
            assumed_rate = Some(setup.rate);
            let first = found.audio[0].0;
            setup.channels = if window
                .head(first, 1)
                .first()
                .is_some_and(|byte| byte >> 5 == 0)
            {
                1
            } else {
                2
            };
            setup.config = aac_config(setup.fs_index, setup.channels);
        }
        tracks.push(audio_track(&found, &setup));
    }
    let movie_scale = reference.map_or(1000, |movie| movie.timescale);
    let duration = tracks
        .iter()
        .map(|track| mp4::scale(track.total_duration(), track.timescale, movie_scale))
        .max()
        .unwrap_or(0);
    let mut movie = synth::movie("MP4", tracks, movie_scale, duration, 0, size);
    movie.ftyp = ftyp;
    Ok(Salvage {
        skipped_bytes: found.skipped,
        tail_bytes: found.tail,
        assumed_rate,
        movie,
    })
}

fn audio_from_reference(track: &Track) -> Option<AudioSetup> {
    let config = mp4::sound_entry(track)
        .and_then(|entry| entry.decoder_config())
        .filter(|_| &track.codec == b"mp4a")?;
    let (fs_index, channels) = audio_config(&config)?;
    Some(AudioSetup {
        fs_index,
        rate: sample_rate_of(fs_index),
        template: Some(track.clone()),
        channels,
        config,
    })
}

fn aac_config(fs_index: u8, channels: u16) -> Vec<u8> {
    let channels = channels as u8;
    vec![
        (2 << 3) | (fs_index >> 1),
        ((fs_index & 1) << 7) | (channels << 3),
    ]
}

fn set_of(sets: &[(u8, Vec<u8>)], kind: u8) -> Vec<u8> {
    sets.iter()
        .find(|(found, _)| *found == kind)
        .map(|(_, nal)| nal.clone())
        .unwrap_or_default()
}

fn video_track(
    found: &Found,
    video: &mut VideoSetup,
    sets: &[(u8, Vec<u8>)],
    audio: Option<&AudioSetup>,
) -> Result<Track> {
    let hevc = video.hevc;
    let video_scale = video
        .template
        .as_ref()
        .map_or(90_000, |track| track.timescale);
    let fallback = video
        .template
        .as_ref()
        .filter(|track| !track.samples.is_empty() && track.total_duration() > 0)
        .map_or(f64::from(FALLBACK_RATE), |track| {
            track.samples.len() as f64 * f64::from(track.timescale) / track.total_duration() as f64
        });
    let times = display_times(
        found,
        &video.rules,
        video_scale,
        audio.map(|setup| setup.rate),
        fallback,
        frame_grid(video.template.as_ref()),
    );
    let timed: Vec<Timed> = found
        .video
        .iter()
        .zip(&times)
        .map(|((offset, length, sync, _, _), pts)| Timed {
            pts: *pts,
            offset: *offset,
            size: *length as u32,
            sync: *sync,
            duration: None,
        })
        .collect();
    let default_duration = (f64::from(video_scale) / fallback).round().max(1.0) as u32;
    let (samples, _, _) = synth::samples(&timed, default_duration);
    if let Some(mut track) = video.template.take() {
        track.samples = samples;
        track.edit = Edit::default();
        track.ctts_signed = false;
        track.copyable = true;
        track.scattered = None;
        return Ok(track);
    }
    let record = if hevc {
        super::codecs::hvcc_record(&set_of(sets, 32), &set_of(sets, 33), &set_of(sets, 34))
    } else {
        super::remux::avcc(&set_of(sets, 7), &set_of(sets, 8))
    }
    .ok_or_else(|| unsupported("the recording's codec settings are damaged; give `reference`"))?;
    let (width, height) = dimensions(sets, hevc).unwrap_or((0, 0));
    Ok(synth::track(Spec {
        id: 1,
        timescale: video_scale,
        entry: Entry::Video {
            codec: if hevc { *b"hvc1" } else { *b"avc1" },
            width,
            height,
            config: Some((if hevc { *b"hvcC" } else { *b"avcC" }, record)),
        },
        samples,
        edit: Edit::default(),
        language: String::new(),
        source_codec: if hevc { "HEVC" } else { "H.264" }.to_owned(),
        copyable: true,
        pcm_frame: None,
    }))
}

fn audio_track(found: &Found, setup: &AudioSetup) -> Track {
    let samples: Vec<Sample> = found
        .audio
        .iter()
        .map(|(offset, length)| Sample {
            offset: *offset,
            size: *length as u32,
            duration: AAC_FRAME,
            cts: 0,
            sync: true,
        })
        .collect();
    if let Some(template) = &setup.template {
        let mut track = template.clone();
        track.samples = samples;
        track.edit = Edit {
            media_time: template.edit.media_time.max(0),
            ..Edit::default()
        };
        track.copyable = true;
        track.scattered = None;
        return track;
    }
    synth::track(Spec {
        id: 2,
        timescale: setup.rate,
        entry: Entry::Audio {
            codec: *b"mp4a",
            channels: setup.channels,
            rate: setup.rate,
            bits: 16,
            config: Some((*b"esds", synth::esds(0x40, 5, &setup.config))),
        },
        samples,
        edit: Edit::default(),
        language: String::new(),
        source_codec: "AAC".to_owned(),
        copyable: true,
        pcm_frame: None,
    })
}

fn dimensions(sets: &[(u8, Vec<u8>)], hevc: bool) -> Option<(u16, u16)> {
    if hevc {
        let rules = rules_from(sets, true)?;
        return Some((
            u16::try_from(rules.width).ok()?,
            u16::try_from(rules.height).ok()?,
        ));
    }
    let sps = &sets.iter().find(|(kind, _)| *kind == 7)?.1;
    let framed = [&[0, 0, 0, 1][..], sps].concat();
    let units = super::h264_decoder::nal::parse_annex_b(&framed);
    let info = super::h264_decoder::nal::parse_sps_info(units.first()?).ok()?;
    Some((
        u16::try_from(info.width).ok()?,
        u16::try_from(info.height).ok()?,
    ))
}
