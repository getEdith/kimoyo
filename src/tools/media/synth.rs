use super::mp4::{self, Edit, Kind, Movie, Node, Sample, Track};

pub const IDENTITY: [i32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];

pub enum Entry {
    Video {
        codec: Kind,
        width: u16,
        height: u16,
        config: Option<(Kind, Vec<u8>)>,
    },
    Audio {
        codec: Kind,
        channels: u16,
        rate: u32,
        bits: u16,
        config: Option<(Kind, Vec<u8>)>,
    },
    Other {
        handler: Kind,
        codec: Kind,
    },
}

fn encoded(kind: Kind, payload: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::new();
    Node::leaf(kind, payload).encode(&mut out);
    out
}

fn descriptor(tag: u8, body: &[u8]) -> Vec<u8> {
    let length = body.len() as u32;
    let mut out = vec![
        tag,
        0x80 | ((length >> 21) & 0x7f) as u8,
        0x80 | ((length >> 14) & 0x7f) as u8,
        0x80 | ((length >> 7) & 0x7f) as u8,
        (length & 0x7f) as u8,
    ];
    out.extend_from_slice(body);
    out
}

pub fn esds(object_type: u8, stream_type: u8, specific: &[u8]) -> Vec<u8> {
    let mut config = vec![object_type, (stream_type << 2) | 1, 0, 0, 0];
    config.extend_from_slice(&[0; 8]);
    if !specific.is_empty() {
        config.extend_from_slice(&descriptor(5, specific));
    }
    let mut es = vec![0, 1, 0];
    es.extend_from_slice(&descriptor(4, &config));
    es.extend_from_slice(&descriptor(6, &[2]));
    let mut out = vec![0, 0, 0, 0];
    out.extend_from_slice(&descriptor(3, &es));
    out
}

pub fn dops(opus_head: &[u8]) -> Option<Vec<u8>> {
    if opus_head.len() < 19 || !opus_head.starts_with(b"OpusHead") {
        return None;
    }
    let channels = opus_head[9];
    let skip = u16::from_le_bytes([opus_head[10], opus_head[11]]);
    let rate = u32::from_le_bytes([opus_head[12], opus_head[13], opus_head[14], opus_head[15]]);
    let gain = i16::from_le_bytes([opus_head[16], opus_head[17]]);
    let family = opus_head[18];
    let mut out = vec![0, channels];
    out.extend_from_slice(&skip.to_be_bytes());
    out.extend_from_slice(&rate.to_be_bytes());
    out.extend_from_slice(&gain.to_be_bytes());
    out.push(family);
    if family != 0 {
        out.extend_from_slice(opus_head.get(19..21 + usize::from(channels))?);
    }
    Some(out)
}

pub fn dfla(codec_private: &[u8]) -> Option<Vec<u8>> {
    let mut blocks = codec_private.strip_prefix(b"fLaC")?.to_vec();
    let mut at = 0;
    let mut last = None;
    while at + 4 <= blocks.len() {
        last = Some(at);
        let length = u32::from_be_bytes([0, blocks[at + 1], blocks[at + 2], blocks[at + 3]]);
        at += 4 + length as usize;
    }
    if at != blocks.len() {
        return None;
    }
    let last = last?;
    if let Some(flag) = blocks.get_mut(last) {
        *flag |= 0x80;
    }
    let mut out = vec![0, 0, 0, 0];
    out.append(&mut blocks);
    Some(out)
}

fn stsd(entry: &Entry) -> (Kind, Kind, Vec<u8>, Node) {
    let mut body = vec![0, 0, 0, 0, 0, 0, 0, 1];
    let (handler, codec, media_header) = match entry {
        Entry::Video {
            codec,
            width,
            height,
            config,
        } => {
            body.extend_from_slice(&[0; 16]);
            body.extend_from_slice(&width.to_be_bytes());
            body.extend_from_slice(&height.to_be_bytes());
            body.extend_from_slice(&0x0048_0000u32.to_be_bytes());
            body.extend_from_slice(&0x0048_0000u32.to_be_bytes());
            body.extend_from_slice(&[0; 4]);
            body.extend_from_slice(&1u16.to_be_bytes());
            body.extend_from_slice(&[0; 32]);
            body.extend_from_slice(&[0, 0x18, 0xff, 0xff]);
            if let Some((kind, payload)) = config {
                body.extend_from_slice(&encoded(*kind, payload.clone()));
            }
            (
                *b"vide",
                *codec,
                Node::leaf(*b"vmhd", vec![0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]),
            )
        }
        Entry::Audio {
            codec,
            channels,
            rate,
            bits,
            config,
        } => {
            body.extend_from_slice(&[0; 8]);
            body.extend_from_slice(&channels.to_be_bytes());
            body.extend_from_slice(&bits.to_be_bytes());
            body.extend_from_slice(&[0; 4]);
            body.extend_from_slice(&(rate.min(&65_535) << 16).to_be_bytes());
            if let Some((kind, payload)) = config {
                body.extend_from_slice(&encoded(*kind, payload.clone()));
            }
            (*b"soun", *codec, Node::leaf(*b"smhd", vec![0; 8]))
        }
        Entry::Other { handler, codec } => (*handler, *codec, Node::leaf(*b"nmhd", vec![0; 4])),
    };
    let mut table = vec![0, 0, 0, 0, 0, 0, 0, 1];
    table.extend_from_slice(&encoded(codec, body));
    (handler, codec, table, media_header)
}

pub struct Spec {
    pub id: u32,
    pub timescale: u32,
    pub entry: Entry,
    pub samples: Vec<Sample>,
    pub edit: Edit,
    pub language: String,
    pub source_codec: String,
    pub copyable: bool,
    pub pcm_frame: Option<u32>,
}

pub fn track(spec: Spec) -> Track {
    let (handler, codec, table, media_header) = stsd(&spec.entry);
    let (width, height, coded_size, channels, sample_rate) = match &spec.entry {
        Entry::Video { width, height, .. } => (
            f64::from(*width),
            f64::from(*height),
            Some((*width, *height)),
            None,
            None,
        ),
        Entry::Audio { channels, rate, .. } => (0.0, 0.0, None, Some(*channels), Some(*rate)),
        Entry::Other { .. } => (0.0, 0.0, None, None, None),
    };
    let now = (mp4::now_1904() as u32).to_be_bytes();
    let mut tkhd = vec![0, 0, 0, 3];
    tkhd.extend_from_slice(&now);
    tkhd.extend_from_slice(&now);
    tkhd.extend_from_slice(&spec.id.to_be_bytes());
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&[0; 4]);
    let volume: u16 = if handler == *b"soun" { 0x0100 } else { 0 };
    tkhd.extend_from_slice(&volume.to_be_bytes());
    tkhd.extend_from_slice(&[0; 2]);
    tkhd.extend_from_slice(&mp4::matrix_bytes(&IDENTITY));
    tkhd.extend_from_slice(&(((width as u32) << 16).to_be_bytes()));
    tkhd.extend_from_slice(&(((height as u32) << 16).to_be_bytes()));
    let mut mdhd = vec![0, 0, 0, 0];
    mdhd.extend_from_slice(&now);
    mdhd.extend_from_slice(&now);
    mdhd.extend_from_slice(&spec.timescale.to_be_bytes());
    mdhd.extend_from_slice(&[0, 0, 0, 0, 0x55, 0xc4, 0, 0]);
    let mut hdlr = vec![0, 0, 0, 0, 0, 0, 0, 0];
    hdlr.extend_from_slice(&handler);
    hdlr.extend_from_slice(&[0; 12]);
    hdlr.extend_from_slice(b"Kimoyo\0");
    let dref = encoded(
        *b"dref",
        vec![
            0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 12, b'u', b'r', b'l', b' ', 0, 0, 0, 1,
        ],
    );
    let node = Node::parent(
        *b"trak",
        vec![
            Node::leaf(*b"tkhd", tkhd),
            Node::parent(
                *b"mdia",
                vec![
                    Node::leaf(*b"mdhd", mdhd),
                    Node::leaf(*b"hdlr", hdlr),
                    Node::parent(
                        *b"minf",
                        vec![
                            media_header,
                            Node::leaf(*b"dinf", dref),
                            Node::parent(*b"stbl", vec![Node::leaf(*b"stsd", table)]),
                        ],
                    ),
                ],
            ),
        ],
    );
    Track {
        node,
        id: spec.id,
        handler,
        timescale: spec.timescale.max(1),
        codec,
        width,
        height,
        matrix: IDENTITY,
        coded_size,
        channels,
        sample_rate,
        language: spec.language,
        samples: spec.samples,
        pcm_frame: spec.pcm_frame,
        edit: spec.edit,
        ctts_signed: false,
        source_codec: Some(spec.source_codec),
        copyable: spec.copyable,
        scattered: None,
        container_format: None,
    }
}

pub fn add_entry_boxes(track: &mut Track, boxes: &[(Kind, Vec<u8>)]) {
    let Some(stsd) = track.node.find_mut(&[b"mdia", b"minf", b"stbl", b"stsd"]) else {
        return;
    };
    let Some(size) = stsd
        .payload
        .get(8..12)
        .map(|head| u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize)
        .filter(|size| (86..=stsd.payload.len() - 8).contains(size))
    else {
        return;
    };
    let mut added = Vec::new();
    for (kind, payload) in boxes {
        let children = &stsd.payload[8 + 86..8 + size];
        if super::h264::child_box(children, *kind).is_none() {
            added.extend_from_slice(&encoded(*kind, payload.clone()));
        }
    }
    let Ok(grown) = u32::try_from(size + added.len()) else {
        return;
    };
    let end = 8 + size;
    stsd.payload.splice(end..end, added);
    stsd.payload[8..12].copy_from_slice(&grown.to_be_bytes());
}

pub fn movie(
    container: &'static str,
    tracks: Vec<Track>,
    timescale: u32,
    duration: u64,
    created: u64,
    file_size: u64,
) -> Movie {
    let next_id = tracks.iter().map(|track| track.id).max().unwrap_or(0) + 1;
    let mut mvhd = vec![0, 0, 0, 0];
    mvhd.extend_from_slice(&(created as u32).to_be_bytes());
    mvhd.extend_from_slice(&(created as u32).to_be_bytes());
    mvhd.extend_from_slice(&timescale.to_be_bytes());
    mvhd.extend_from_slice(&(duration.min(u64::from(u32::MAX)) as u32).to_be_bytes());
    mvhd.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    mvhd.extend_from_slice(&0x0100u16.to_be_bytes());
    mvhd.extend_from_slice(&[0; 10]);
    mvhd.extend_from_slice(&mp4::matrix_bytes(&IDENTITY));
    mvhd.extend_from_slice(&[0; 24]);
    mvhd.extend_from_slice(&next_id.to_be_bytes());
    Movie {
        ftyp: None,
        brand: String::new(),
        moov: Node::parent(*b"moov", vec![Node::leaf(*b"mvhd", mvhd)]),
        timescale: timescale.max(1),
        duration,
        created,
        tracks,
        file_size,
        moov_start: None,
        container: Some(container),
        fragmented: false,
        warnings: Vec::new(),
    }
}

pub struct Timed {
    pub pts: i64,
    pub offset: u64,
    pub size: u32,
    pub sync: bool,
    pub duration: Option<u32>,
}

pub fn samples(frames: &[Timed], fallback: u32) -> (Vec<Sample>, i64, i64) {
    let mut sorted: Vec<i64> = frames.iter().map(|frame| frame.pts).collect();
    sorted.sort_unstable();
    let delay = frames
        .iter()
        .zip(&sorted)
        .map(|(frame, dts)| dts - frame.pts)
        .max()
        .unwrap_or(0)
        .max(0);
    let first = sorted.first().copied().unwrap_or(0);
    let mut out = Vec::with_capacity(frames.len());
    for (index, frame) in frames.iter().enumerate() {
        let dts = sorted[index] - delay;
        let duration = match sorted.get(index + 1) {
            Some(next) => (next - sorted[index]).max(0) as u32,
            None => frame.duration.unwrap_or(if fallback > 1 || index == 0 {
                fallback
            } else {
                (sorted[index] - sorted[index - 1]).max(1) as u32
            }),
        };
        out.push(Sample {
            offset: frame.offset,
            size: frame.size,
            duration,
            cts: (frame.pts - dts).clamp(0, i64::from(i32::MAX)) as i32,
            sync: frame.sync,
        });
    }
    (out, first, delay)
}
