use filmcraft_ac3::{Decoder, Error as Ac3Error, parse_header};
use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::CodecInfo;
use symphonia::core::codecs::audio::well_known::{CODEC_ID_AC3, CODEC_ID_EAC3};
use symphonia::core::codecs::audio::{
    AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
};
use symphonia::core::codecs::registry::{RegisterableAudioDecoder, SupportedAudioCodec};
use symphonia::core::errors::{Error, Result};
use symphonia::core::packet::PacketRef;

use super::planar::Planar;

const SUPPORTED: &[SupportedAudioCodec] = &[
    SupportedAudioCodec {
        id: CODEC_ID_AC3,
        info: CodecInfo {
            short_name: "ac3",
            long_name: "Dolby Digital (AC-3)",
            profiles: &[],
        },
    },
    SupportedAudioCodec {
        id: CODEC_ID_EAC3,
        info: CodecInfo {
            short_name: "eac3",
            long_name: "Dolby Digital Plus (E-AC-3)",
            profiles: &[],
        },
    },
];

pub const SYNC: [u8; 2] = [0x0B, 0x77];

pub fn frame_len(data: &[u8]) -> Option<usize> {
    parse_header(data)
        .ok()
        .map(|header| header.frame_bytes)
        .filter(|len| *len >= 7)
}

pub fn stream_info(data: &[u8]) -> Option<(u32, bool)> {
    parse_header(data)
        .ok()
        .map(|header| (header.sample_rate, header.is_eac3()))
}

pub struct Ac3Decoder {
    params: AudioCodecParameters,
    info: &'static CodecInfo,
    inner: Decoder,
    output: Planar,
}

fn decode_error(error: Ac3Error) -> Error {
    match error {
        Ac3Error::Unsupported(_) => {
            Error::Unsupported("ac3: the stream uses an E-AC-3 tool that is not supported")
        }
        Ac3Error::NoSync | Ac3Error::Invalid(_) => Error::DecodeError("ac3: damaged frame"),
    }
}

impl Ac3Decoder {
    fn decode_packet(&mut self, mut data: &[u8]) -> Result<()> {
        self.output.clear();
        while data.len() >= 7 {
            if data[..2] != SYNC {
                let next = data[1..]
                    .windows(2)
                    .position(|pair| pair == SYNC)
                    .map_or(data.len(), |at| at + 1);
                data = &data[next..];
                continue;
            }
            let header = parse_header(data).map_err(decode_error)?;
            if header.frame_bytes < 7 || header.frame_bytes > data.len() {
                return Err(Error::DecodeError("ac3: truncated frame"));
            }
            let (frame, rest) = data.split_at(header.frame_bytes);
            data = rest;
            if !header.is_primary() {
                continue;
            }
            let decoded = self.inner.decode(frame).map_err(decode_error)?;
            self.output
                .push(decoded.header.sample_rate, &decoded.channels)?;
        }
        Ok(())
    }
}

impl AudioDecoder for Ac3Decoder {
    fn reset(&mut self) {
        self.inner.reset();
    }

    fn codec_info(&self) -> &CodecInfo {
        self.info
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

impl RegisterableAudioDecoder for Ac3Decoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        _options: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>> {
        let info = SUPPORTED
            .iter()
            .find(|codec| codec.id == params.codec)
            .map(|codec| &codec.info)
            .ok_or(Error::Unsupported("ac3: unknown codec"))?;
        Ok(Box::new(Self {
            params: params.clone(),
            info,
            inner: Decoder::new(),
            output: Planar::default(),
        }))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        SUPPORTED
    }
}
