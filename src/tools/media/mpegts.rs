use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};

const SYNC: u8 = 0x47;
const PACKET: usize = 188;
const PROBE_PACKETS: usize = 5;
const PAT_PID: u16 = 0;
const NULL_PID: u16 = 0x1fff;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Framing {
    pub unit: u64,
    pub lead: u64,
    pub start: u64,
}

pub fn framing(head: &[u8]) -> Option<Framing> {
    for unit in [PACKET as u64, PACKET as u64 + 4] {
        let lead = unit - PACKET as u64;
        for start in 0..unit {
            let fits = (0..PROBE_PACKETS as u64)
                .all(|index| head.get((start + lead + index * unit) as usize) == Some(&SYNC));
            if fits {
                return Some(Framing { unit, lead, start });
            }
        }
    }
    None
}

pub struct Packet<'a> {
    pub pid: u16,
    pub start: bool,
    pub counter: u8,
    pub payload: &'a [u8],
    pub random_access: bool,
    pub discontinuity: bool,
    pub scrambled: bool,
}

pub fn packet(data: &[u8]) -> Option<Packet<'_>> {
    if data.len() < PACKET || data[0] != SYNC || data[1] & 0x80 != 0 {
        return None;
    }
    let pid = (u16::from(data[1] & 0x1f) << 8) | u16::from(data[2]);
    let control = (data[3] >> 4) & 3;
    let mut at = 4;
    let (mut random_access, mut discontinuity) = (false, false);
    if control & 2 != 0 {
        let length = usize::from(data[4]);
        if length > 0 {
            discontinuity = data[5] & 0x80 != 0;
            random_access = data[5] & 0x40 != 0;
        }
        at = 5 + length;
        if at > PACKET {
            return None;
        }
    }
    let payload = if control & 1 != 0 {
        &data[at..PACKET]
    } else {
        &[][..]
    };
    Some(Packet {
        pid,
        start: data[1] & 0x40 != 0,
        counter: data[3] & 0x0f,
        payload,
        random_access,
        discontinuity,
        scrambled: data[3] & 0xc0 != 0,
    })
}

fn without_header(stream_id: u8) -> bool {
    matches!(
        stream_id,
        0xbc | 0xbe | 0xbf | 0xf0 | 0xf1 | 0xf2 | 0xf8 | 0xff
    )
}

pub fn timestamp(bytes: &[u8]) -> Option<u64> {
    let bytes = bytes.get(..5)?;
    Some(
        (u64::from(bytes[0] >> 1) & 7) << 30
            | u64::from(bytes[1]) << 22
            | u64::from(bytes[2] >> 1) << 15
            | u64::from(bytes[3]) << 7
            | u64::from(bytes[4] >> 1),
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Times {
    pub pts: Option<u64>,
    pub dts: Option<u64>,
}

pub fn pes_times(header: &[u8]) -> Times {
    if header.len() < 9 || without_header(header[3]) || header[6] >> 6 != 2 {
        return Times::default();
    }
    match header[7] >> 6 {
        2 => Times {
            pts: timestamp(&header[9..]),
            dts: None,
        },
        3 => Times {
            pts: timestamp(&header[9..]),
            dts: timestamp(&header[14..]),
        },
        _ => Times::default(),
    }
}

#[derive(Clone, Default)]
pub struct Pes {
    header: Vec<u8>,
    collecting: bool,
    started: bool,
}

impl Pes {
    fn header_length(&self) -> Option<usize> {
        if self.header.len() < 6 {
            return None;
        }
        if without_header(self.header[3]) {
            return Some(6);
        }
        self.header.get(8).map(|length| 9 + usize::from(*length))
    }

    pub fn feed(
        &mut self,
        start: bool,
        mut payload: &[u8],
        mut header: impl FnMut(&[u8]),
        mut data: impl FnMut(&[u8]),
    ) {
        if start {
            self.header.clear();
            self.collecting = true;
            self.started = true;
        }
        if !self.started {
            return;
        }
        if self.collecting {
            loop {
                let wanted = self.header_length().unwrap_or(9);
                if self.header.len() >= wanted {
                    break;
                }
                let Some((&byte, rest)) = payload.split_first() else {
                    return;
                };
                self.header.push(byte);
                payload = rest;
                if self.header.len() == 3 && self.header[..3] != [0, 0, 1] {
                    self.collecting = false;
                    self.started = false;
                    return;
                }
            }
            self.collecting = false;
            header(&self.header);
        }
        if !payload.is_empty() {
            data(payload);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Unit {
    pub vpos: u64,
    pub fpos: u64,
    pub times: Times,
    pub random_access: bool,
}

#[derive(Default)]
pub struct PidIndex {
    pub units: Vec<Unit>,
    pub length: u64,
    pub stream_id: Option<u8>,
    pub discontinuities: Vec<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct Elementary {
    pub stream_type: u8,
    pub pid: u16,
    pub descriptors: Vec<(u8, Vec<u8>)>,
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub number: u16,
    pub pmt_pid: u16,
    pub pcr_pid: u16,
    pub streams: Vec<Elementary>,
}

#[derive(Default)]
struct Section {
    data: Vec<u8>,
    open: bool,
}

impl Section {
    fn feed(&mut self, packet: &Packet<'_>) -> Option<Vec<u8>> {
        let mut payload = packet.payload;
        if packet.start {
            let pointer = usize::from(*payload.first()?);
            let continuation = payload.get(1..1 + pointer)?;
            if self.open {
                self.data.extend_from_slice(continuation);
            }
            payload = payload.get(1 + pointer..)?;
            self.data.clear();
            self.open = true;
        }
        if !self.open {
            return None;
        }
        self.data.extend_from_slice(payload);
        let length =
            3 + usize::from(u16::from_be_bytes([*self.data.get(1)?, *self.data.get(2)?]) & 0x0fff);
        if self.data.len() < length {
            return None;
        }
        self.open = false;
        Some(self.data[..length].to_vec())
    }
}

fn section_body(section: &[u8], table: u8) -> Option<&[u8]> {
    if section.len() < 12 || section[0] != table {
        return None;
    }
    section.get(8..section.len() - 4)
}

fn parse_pat(section: &[u8]) -> Option<Vec<(u16, u16)>> {
    let body = section_body(section, 0)?;
    Some(
        body.chunks_exact(4)
            .map(|entry| {
                (
                    u16::from_be_bytes([entry[0], entry[1]]),
                    (u16::from(entry[2] & 0x1f) << 8) | u16::from(entry[3]),
                )
            })
            .filter(|(number, _)| *number != 0)
            .collect(),
    )
}

fn descriptors(mut data: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    while data.len() >= 2 {
        let length = usize::from(data[1]);
        let Some(body) = data.get(2..2 + length) else {
            break;
        };
        out.push((data[0], body.to_vec()));
        data = &data[2 + length..];
    }
    out
}

fn parse_pmt(section: &[u8], number: u16, pmt_pid: u16) -> Option<Program> {
    let body = section_body(section, 2)?;
    let pcr_pid = (u16::from(body.first()? & 0x1f) << 8) | u16::from(*body.get(1)?);
    let info = usize::from(u16::from_be_bytes([*body.get(2)?, *body.get(3)?]) & 0x0fff);
    let mut rest = body.get(4 + info..)?;
    let mut streams = Vec::new();
    while rest.len() >= 5 {
        let stream_type = rest[0];
        let pid = (u16::from(rest[1] & 0x1f) << 8) | u16::from(rest[2]);
        let length = usize::from(u16::from_be_bytes([rest[3], rest[4]]) & 0x0fff);
        let Some(info) = rest.get(5..5 + length) else {
            break;
        };
        streams.push(Elementary {
            stream_type,
            pid,
            descriptors: descriptors(info),
        });
        rest = &rest[5 + length..];
    }
    Some(Program {
        number,
        pmt_pid,
        pcr_pid,
        streams,
    })
}

pub struct Scan {
    pub framing: Framing,
    pub programs: Vec<Program>,
    pub pids: HashMap<u16, PidIndex>,
    pub scrambled: bool,
}

struct PidState {
    pes: Pes,
    counter: Option<u8>,
}

fn fresh_payload(counter: &mut Option<u8>, packet: &Packet<'_>) -> bool {
    if packet.payload.is_empty() {
        return false;
    }
    if *counter == Some(packet.counter) && !packet.discontinuity {
        return false;
    }
    *counter = Some(packet.counter);
    true
}

pub fn scan(path: &Path) -> Result<Scan> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata()?.len();
    let mut file = BufReader::with_capacity(1 << 20, file);
    let mut head = vec![0u8; (PACKET + 4) * (PROBE_PACKETS + 1) * 2];
    let got = read_full(&mut file, &mut head)?;
    head.truncate(got);
    let framing = framing(&head).ok_or_else(|| anyhow::anyhow!("not an MPEG transport stream"))?;
    file.seek(SeekFrom::Start(framing.start))?;
    let mut unit = vec![0u8; framing.unit as usize];
    let mut sections: HashMap<u16, Section> = HashMap::new();
    let mut pmt_pids: HashMap<u16, u16> = HashMap::new();
    let mut programs: Vec<Program> = Vec::new();
    let mut order: Vec<u16> = Vec::new();
    let mut states: HashMap<u16, PidState> = HashMap::new();
    let mut pids: HashMap<u16, PidIndex> = HashMap::new();
    let mut scrambled = false;
    let mut fpos = framing.start;
    while fpos + framing.unit <= size {
        if read_full(&mut file, &mut unit)? < unit.len() {
            break;
        }
        let at = fpos;
        fpos += framing.unit;
        let Some(packet) = packet(&unit[framing.lead as usize..]) else {
            continue;
        };
        if packet.pid == NULL_PID {
            continue;
        }
        if packet.pid == PAT_PID || pmt_pids.contains_key(&packet.pid) {
            if packet.payload.is_empty() {
                continue;
            }
            let Some(section) = sections.entry(packet.pid).or_default().feed(&packet) else {
                continue;
            };
            if packet.pid == PAT_PID {
                if let Some(entries) = parse_pat(&section) {
                    for (number, pid) in entries {
                        if !order.contains(&number) {
                            order.push(number);
                            pmt_pids.insert(pid, number);
                        }
                    }
                }
            } else if let Some(&number) = pmt_pids.get(&packet.pid) {
                if !programs.iter().any(|program| program.number == number) {
                    if let Some(program) = parse_pmt(&section, number, packet.pid) {
                        programs.push(program);
                    }
                }
            }
            continue;
        }
        let state = states.entry(packet.pid).or_insert(PidState {
            pes: Pes::default(),
            counter: None,
        });
        if packet.discontinuity {
            pids.entry(packet.pid).or_default().discontinuities.push(at);
        }
        if !fresh_payload(&mut state.counter, &packet) {
            continue;
        }
        if packet.scrambled {
            scrambled = true;
            continue;
        }
        let index = pids.entry(packet.pid).or_default();
        let (random_access, start) = (packet.random_access, packet.start);
        let mut length = index.length;
        let mut opened = None;
        state.pes.feed(
            start,
            packet.payload,
            |header| {
                opened = Some((header[3], pes_times(header)));
            },
            |data| length += data.len() as u64,
        );
        if let Some((stream_id, times)) = opened {
            index.stream_id.get_or_insert(stream_id);
            index.units.push(Unit {
                vpos: index.length,
                fpos: at,
                times,
                random_access,
            });
        }
        index.length = length;
    }
    programs.sort_by_key(|program| order.iter().position(|number| *number == program.number));
    Ok(Scan {
        framing,
        programs,
        pids,
        scrambled,
    })
}

fn read_full(reader: &mut impl Read, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..])? {
            0 => break,
            count => filled += count,
        }
    }
    Ok(filled)
}

pub struct View {
    file: BufReader<File>,
    framing: Framing,
    pid: u16,
    units: Arc<[Unit]>,
    length: u64,
    vpos: u64,
    next: u64,
    end: u64,
    pes: Pes,
    counter: Option<u8>,
    pending: Vec<u8>,
    taken: usize,
    packet: Vec<u8>,
}

impl View {
    pub fn open(
        path: &Path,
        framing: Framing,
        pid: u16,
        units: Arc<[Unit]>,
        length: u64,
    ) -> io::Result<Self> {
        let file = File::open(path)?;
        let end = file.metadata()?.len();
        let mut view = Self {
            file: BufReader::with_capacity(1 << 16, file),
            framing,
            pid,
            units,
            length,
            vpos: 0,
            next: framing.start,
            end,
            pes: Pes::default(),
            counter: None,
            pending: Vec::new(),
            taken: 0,
            packet: vec![0u8; framing.unit as usize],
        };
        view.restart(0)?;
        Ok(view)
    }

    pub fn len(&self) -> u64 {
        self.length
    }

    fn restart(&mut self, target: u64) -> io::Result<()> {
        let mark = self
            .units
            .partition_point(|unit| unit.vpos <= target)
            .checked_sub(1)
            .map(|index| self.units[index]);
        let (vpos, fpos) = mark.map_or((0, self.framing.start), |unit| (unit.vpos, unit.fpos));
        self.vpos = vpos;
        self.next = fpos;
        self.pes = Pes::default();
        self.counter = None;
        self.pending.clear();
        self.taken = 0;
        self.file.seek(SeekFrom::Start(fpos))?;
        Ok(())
    }

    fn fill(&mut self) -> io::Result<bool> {
        self.pending.clear();
        self.taken = 0;
        while self.pending.is_empty() {
            if self.next + self.framing.unit > self.end {
                return Ok(false);
            }
            if read_full(&mut self.file, &mut self.packet)? < self.packet.len() {
                return Ok(false);
            }
            self.next += self.framing.unit;
            let lead = self.framing.lead as usize;
            let Some(packet) = packet(&self.packet[lead..]) else {
                continue;
            };
            if packet.pid != self.pid
                || !fresh_payload(&mut self.counter, &packet)
                || packet.scrambled
            {
                continue;
            }
            let pending = &mut self.pending;
            self.pes.feed(
                packet.start,
                packet.payload,
                |_| {},
                |data| pending.extend_from_slice(data),
            );
        }
        Ok(true)
    }

    fn skip(&mut self, mut count: u64) -> io::Result<()> {
        while count > 0 {
            if self.taken >= self.pending.len() && !self.fill()? {
                return Ok(());
            }
            let step = count.min((self.pending.len() - self.taken) as u64);
            self.taken += step as usize;
            self.vpos += step;
            count -= step;
        }
        Ok(())
    }
}

impl Read for View {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.taken >= self.pending.len() && !self.fill()? {
            return Ok(0);
        }
        let count = buffer.len().min(self.pending.len() - self.taken);
        buffer[..count].copy_from_slice(&self.pending[self.taken..self.taken + count]);
        self.taken += count;
        self.vpos += count as u64;
        Ok(count)
    }
}

impl Seek for View {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let target = match position {
            SeekFrom::Start(target) => target,
            SeekFrom::End(delta) => self.length.saturating_add_signed(delta),
            SeekFrom::Current(delta) => self.vpos.saturating_add_signed(delta),
        };
        let ahead = target.checked_sub(self.vpos);
        match ahead {
            Some(distance) if distance < (1 << 20) => self.skip(distance)?,
            _ => {
                self.restart(target)?;
                let distance = target - self.vpos;
                self.skip(distance)?;
            }
        }
        Ok(self.vpos)
    }
}
