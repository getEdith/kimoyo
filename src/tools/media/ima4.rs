use symphonia::core::audio::{
    AsGenericAudioBufferRef, AudioBuffer, AudioMut, AudioSpec, GenericAudioBufferRef,
};
use symphonia::core::codecs::CodecInfo;
use symphonia::core::codecs::audio::well_known::CODEC_ID_ADPCM_IMA_QT;
use symphonia::core::codecs::audio::{
    AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
};
use symphonia::core::codecs::registry::{RegisterableAudioDecoder, SupportedAudioCodec};
use symphonia::core::errors::{Error, Result};
use symphonia::core::packet::PacketRef;

pub const FRAMES: usize = 64;
const PACKET: usize = 34;

const INDEX: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];

const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

const SUPPORTED: &[SupportedAudioCodec] = &[SupportedAudioCodec {
    id: CODEC_ID_ADPCM_IMA_QT,
    info: CodecInfo {
        short_name: "adpcm_ima_qt",
        long_name: "Apple IMA4 ADPCM",
        profiles: &[],
    },
}];

#[derive(Clone, Copy, Default)]
struct Channel {
    predictor: i32,
    step: i32,
}

impl Channel {
    fn start(&mut self, header: u16) {
        let header = header as i16 as i32;
        let step = header & 0x7f;
        let predictor = header & !0x7f;
        if self.step != step || (predictor - self.predictor).abs() > 0x7f {
            self.step = step;
            self.predictor = predictor;
        }
        self.step = self.step.min(88);
    }

    fn expand(&mut self, nibble: u8) -> i16 {
        let step = STEPS[self.step as usize];
        let mut diff = step >> 3;
        if nibble & 4 != 0 {
            diff += step;
        }
        if nibble & 2 != 0 {
            diff += step >> 1;
        }
        if nibble & 1 != 0 {
            diff += step >> 2;
        }
        let predictor = if nibble & 8 == 0 {
            self.predictor + diff
        } else {
            self.predictor - diff
        };
        self.predictor = predictor.clamp(i32::from(i16::MIN), i32::from(i16::MAX));
        self.step = (self.step + INDEX[usize::from(nibble)]).clamp(0, 88);
        self.predictor as i16
    }
}

pub struct Ima4Decoder {
    params: AudioCodecParameters,
    channels: Vec<Channel>,
    buffer: AudioBuffer<i16>,
}

impl Ima4Decoder {
    fn decode_packet(&mut self, data: &[u8]) -> Result<()> {
        let count = self.channels.len();
        let packets = data.len() / (PACKET * count);
        self.buffer.clear();
        self.buffer.render_uninit(Some(packets * FRAMES));
        for packet in 0..packets {
            for (index, channel) in self.channels.iter_mut().enumerate() {
                let start = (packet * count + index) * PACKET;
                let block = &data[start..start + PACKET];
                channel.start(u16::from_be_bytes([block[0], block[1]]));
                let plane = self
                    .buffer
                    .plane_mut(index)
                    .ok_or(Error::DecodeError("ima4: missing channel"))?;
                let samples = &mut plane[packet * FRAMES..(packet + 1) * FRAMES];
                for (pair, byte) in samples.as_chunks_mut::<2>().0.iter_mut().zip(&block[2..]) {
                    pair[0] = channel.expand(byte & 0x0f);
                    pair[1] = channel.expand(byte >> 4);
                }
            }
        }
        Ok(())
    }
}

impl AudioDecoder for Ima4Decoder {
    fn reset(&mut self) {
        self.channels.fill(Channel::default());
    }

    fn codec_info(&self) -> &CodecInfo {
        &SUPPORTED[0].info
    }

    fn codec_params(&self) -> &AudioCodecParameters {
        &self.params
    }

    fn decode_ref(&mut self, packet: &PacketRef<'_>) -> Result<GenericAudioBufferRef<'_>> {
        if let Err(error) = self.decode_packet(packet.data) {
            self.buffer.clear();
            return Err(error);
        }
        Ok(self.buffer.as_generic_audio_buffer_ref())
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult::default()
    }

    fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
        self.buffer.as_generic_audio_buffer_ref()
    }
}

impl RegisterableAudioDecoder for Ima4Decoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        _options: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>> {
        let rate = params
            .sample_rate
            .ok_or(Error::Unsupported("ima4: the sample rate is missing"))?;
        let channels = params
            .channels
            .clone()
            .ok_or(Error::Unsupported("ima4: the channel count is missing"))?;
        let count = channels.count();
        if count == 0 {
            return Err(Error::Unsupported("ima4: the channel count is missing"));
        }
        let capacity = params
            .max_frames_per_packet
            .map_or(FRAMES, |frames| (frames as usize).max(FRAMES));
        Ok(Box::new(Self {
            params: params.clone(),
            channels: vec![Channel::default(); count],
            buffer: AudioBuffer::new(AudioSpec::new(rate, channels), capacity),
        }))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        SUPPORTED
    }
}
