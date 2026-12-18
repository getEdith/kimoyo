use rusty_aac::config::StreamConfig;
use symphonia::core::audio::{Channels, GenericAudioBufferRef};
use symphonia::core::codecs::CodecInfo;
use symphonia::core::codecs::audio::well_known::CODEC_ID_AAC;
use symphonia::core::codecs::audio::{
    AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
};
use symphonia::core::codecs::registry::{RegisterableAudioDecoder, SupportedAudioCodec};
use symphonia::core::errors::{Error, Result};
use symphonia::core::packet::PacketRef;

use super::planar::Planar;

const SUPPORTED: &[SupportedAudioCodec] = &[SupportedAudioCodec {
    id: CODEC_ID_AAC,
    info: CodecInfo {
        short_name: "aac",
        long_name: "Advanced Audio Coding",
        profiles: &[],
    },
}];

fn channel_configuration(channels: Option<&Channels>) -> Option<u8> {
    match channels.map(Channels::count) {
        None => Some(0),
        Some(count @ 1..=6) => u8::try_from(count).ok(),
        Some(8) => Some(7),
        Some(_) => None,
    }
}

fn multichannel(params: &AudioCodecParameters) -> Option<StreamConfig> {
    let stream = match params.extra_data.as_deref() {
        Some(config) => rusty_aac::config::parse(config).ok()?,
        None => StreamConfig::lc(
            2,
            params.sample_rate?,
            channel_configuration(params.channels.as_ref())?,
        ),
    };
    (stream.channels() > 2 || stream.channel_config == 0).then_some(stream)
}

pub struct AacDecoder {
    params: AudioCodecParameters,
    stream: StreamConfig,
    decoder: rusty_aac::AacDecoder,
    output: Planar,
    planes: Vec<Vec<f32>>,
}

impl AacDecoder {
    fn decode_packet(&mut self, data: &[u8]) -> Result<()> {
        self.output.clear();
        let audio = match self.decoder.decode(data, None) {
            Ok(audio) => audio,
            Err(rusty_aac::Error::Again) => return Ok(()),
            Err(rusty_aac::Error::Unsupported(_) | rusty_aac::Error::Unimplemented(_)) => {
                return Err(Error::Unsupported(
                    "aac: this stream uses an unsupported tool",
                ));
            }
            Err(_) => return Err(Error::DecodeError("aac: damaged frame")),
        };
        let channels = usize::from(audio.channels).max(1);
        self.planes.resize_with(channels, Vec::new);
        for (index, plane) in self.planes.iter_mut().enumerate() {
            plane.clear();
            plane.extend(audio.samples.iter().skip(index).step_by(channels));
        }
        self.output.push(audio.sample_rate, &self.planes)
    }
}

impl AudioDecoder for AacDecoder {
    fn reset(&mut self) {
        self.decoder = rusty_aac::AacDecoder::with_stream_config(self.stream.clone());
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

impl RegisterableAudioDecoder for AacDecoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        options: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>> {
        let Some(stream) = multichannel(params) else {
            return symphonia::default::codecs::AacDecoder::try_registry_new(params, options);
        };
        let mut params = params.clone();
        if let Ok(count) = u16::try_from(stream.channels()) {
            if count > 0 {
                params.with_channels(Channels::Discrete(count));
            }
        }
        params.with_sample_rate(stream.ext_sample_rate);
        Ok(Box::new(Self {
            params,
            decoder: rusty_aac::AacDecoder::with_stream_config(stream.clone()),
            stream,
            output: Planar::default(),
            planes: Vec::new(),
        }))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        SUPPORTED
    }
}
