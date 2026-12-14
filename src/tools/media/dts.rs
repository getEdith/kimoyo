use oxideav_dts::{
    CoreStreamDecoder, DtsFrameHeader, FourteenBitByteOrder, SyncWordEncoding,
    decode_audio_coding_header_at, parse_frame_header, parse_frame_header_14bit,
    unpack_14bit_to_16bit,
};
use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::CodecInfo;
use symphonia::core::codecs::audio::well_known::CODEC_ID_DCA;
use symphonia::core::codecs::audio::{
    AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
};
use symphonia::core::codecs::registry::{RegisterableAudioDecoder, SupportedAudioCodec};
use symphonia::core::errors::{Error, Result};
use symphonia::core::packet::PacketRef;

use super::planar::Planar;

const SUPPORTED: &[SupportedAudioCodec] = &[SupportedAudioCodec {
    id: CODEC_ID_DCA,
    info: CodecInfo {
        short_name: "dts",
        long_name: "DTS Coherent Acoustics",
        profiles: &[],
    },
}];

const SYNCS: [([u8; 4], SyncWordEncoding); 4] = [
    ([0x7F, 0xFE, 0x80, 0x01], SyncWordEncoding::RawBigEndian),
    ([0xFE, 0x7F, 0x01, 0x80], SyncWordEncoding::RawLittleEndian),
    (
        [0x1F, 0xFF, 0xE8, 0x00],
        SyncWordEncoding::FourteenBitBigEndian,
    ),
    (
        [0xFF, 0x1F, 0x00, 0xE8],
        SyncWordEncoding::FourteenBitLittleEndian,
    ),
];

const SCALE: f32 = 1.0 / 2_147_483_648.0;

fn sync(data: &[u8]) -> Option<SyncWordEncoding> {
    let head = data.get(..4)?;
    SYNCS
        .iter()
        .find(|(word, _)| word == head)
        .map(|(_, encoding)| *encoding)
}

pub fn is_sync(data: &[u8]) -> bool {
    sync(data).is_some()
}

fn header(data: &[u8]) -> Option<(SyncWordEncoding, DtsFrameHeader, usize)> {
    let encoding = sync(data)?;
    let header = match encoding {
        SyncWordEncoding::RawBigEndian => parse_frame_header(data).ok()?,
        SyncWordEncoding::RawLittleEndian => {
            let mut swapped = data.get(..32)?.to_vec();
            for pair in swapped.as_chunks_mut::<2>().0 {
                pair.swap(0, 1);
            }
            parse_frame_header(&swapped).ok()?
        }
        _ => parse_frame_header_14bit(data).ok()?,
    };
    let len = header.frame_size_container_bytes(encoding) as usize;
    (len >= 16).then_some((encoding, header, len))
}

pub fn frame_len(data: &[u8]) -> Option<usize> {
    header(data).map(|(_, _, len)| len)
}

pub fn sample_rate(data: &[u8]) -> Option<u32> {
    header(data).and_then(|(_, header, _)| header.sample_rate_hz())
}

fn unpack(frame: &[u8], encoding: SyncWordEncoding) -> Result<Vec<u8>> {
    let damaged = |_| Error::DecodeError("dts: damaged frame");
    match encoding {
        SyncWordEncoding::RawBigEndian => Ok(frame.to_vec()),
        SyncWordEncoding::RawLittleEndian => {
            let mut swapped = frame.to_vec();
            for pair in swapped.as_chunks_mut::<2>().0 {
                pair.swap(0, 1);
            }
            Ok(swapped)
        }
        _ => {
            let order = FourteenBitByteOrder::from_sync(encoding)
                .ok_or(Error::DecodeError("dts: damaged frame"))?;
            unpack_14bit_to_16bit(frame, order).map_err(damaged)
        }
    }
}

fn wav_order(amode: u8, primary: usize, lfe: bool) -> Option<Vec<usize>> {
    let coded: &[u8] = match (amode, primary) {
        (0, 1) => &[2],
        (1..=4, 2) => &[0, 1],
        (5, 3) => &[2, 0, 1],
        (6, 3) => &[0, 1, 4],
        (7, 4) => &[2, 0, 1, 4],
        (8, 4) => &[0, 1, 4, 5],
        (9, 5) => &[2, 0, 1, 4, 5],
        _ => return None,
    };
    let mut ranks = coded.to_vec();
    if lfe {
        ranks.push(3);
    }
    let mut order: Vec<usize> = (0..ranks.len()).collect();
    order.sort_by_key(|index| ranks[*index]);
    Some(order)
}

pub struct DtsDecoder {
    params: AudioCodecParameters,
    stream: Option<CoreStreamDecoder>,
    output: Planar,
    planes: Vec<Vec<f32>>,
}

impl DtsDecoder {
    fn decode_frame(&mut self, frame: &[u8], encoding: SyncWordEncoding) -> Result<()> {
        let bytes = unpack(frame, encoding)?;
        let header =
            parse_frame_header(&bytes).map_err(|_| Error::DecodeError("dts: damaged frame"))?;
        let rate = header
            .sample_rate_hz()
            .ok_or(Error::DecodeError("dts: damaged frame"))?;
        let (coding, _) = decode_audio_coding_header_at(
            &bytes,
            header.header_bit_length() as usize,
            header.crc_present,
        )
        .map_err(|_| Error::DecodeError("dts: damaged frame"))?;
        let channels = coding.n_pchs;
        let mut stream = match self.stream.take() {
            Some(stream) if stream.channel_count() == channels => stream,
            _ => CoreStreamDecoder::new(channels),
        };
        let decoded = stream.decode_frame(&bytes, &header);
        let lfe = stream.take_last_lfe_pcm();
        self.stream = Some(stream);
        let mut pcm = decoded.map_err(|_| Error::DecodeError("dts: damaged frame"))?;
        let has_lfe = !lfe.is_empty();
        if has_lfe {
            pcm.push(lfe);
        }
        let order =
            wav_order(header.amode, channels, has_lfe).unwrap_or_else(|| (0..pcm.len()).collect());
        self.planes.resize_with(pcm.len(), Vec::new);
        for (target, index) in self.planes.iter_mut().zip(order) {
            target.clear();
            target.extend(pcm[index].iter().map(|&sample| sample as f32 * SCALE));
        }
        self.output.push(rate, &self.planes)
    }

    fn decode_packet(&mut self, mut data: &[u8]) -> Result<()> {
        self.output.clear();
        if sync(data).is_none() {
            let start = (1..data.len().saturating_sub(3))
                .find(|at| sync(&data[*at..]).is_some())
                .ok_or(Error::DecodeError("dts: no frame in packet"))?;
            data = &data[start..];
        }
        while let Some((encoding, _, len)) = header(data) {
            let Some(frame) = data.get(..len) else {
                return Err(Error::DecodeError("dts: truncated frame"));
            };
            self.decode_frame(frame, encoding)?;
            data = &data[len..];
        }
        Ok(())
    }
}

impl AudioDecoder for DtsDecoder {
    fn reset(&mut self) {
        self.stream = None;
    }

    fn codec_info(&self) -> &CodecInfo {
        &SUPPORTED[0].info
    }

    fn codec_params(&self) -> &AudioCodecParameters {
        &self.params
    }

    fn decode_ref(&mut self, packet: &PacketRef<'_>) -> Result<GenericAudioBufferRef<'_>> {
        if let Err(error) = self.decode_packet(packet.data) {
            self.output.clear();
            return Err(error);
        }
        Ok(self.output.audio())
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult::default()
    }

    fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
        self.output.audio()
    }
}

impl RegisterableAudioDecoder for DtsDecoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        _options: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>> {
        Ok(Box::new(Self {
            params: params.clone(),
            stream: None,
            output: Planar::default(),
            planes: Vec::new(),
        }))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        SUPPORTED
    }
}
