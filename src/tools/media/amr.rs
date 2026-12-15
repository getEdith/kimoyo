use symphonia::core::audio::{
    AsGenericAudioBufferRef, AudioBuffer, AudioMut, AudioSpec, Channels, GenericAudioBufferRef,
    Position,
};
use symphonia::core::codecs::CodecInfo;
use symphonia::core::codecs::audio::{
    AudioCodecId, AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
};
use symphonia::core::codecs::registry::{RegisterableAudioDecoder, SupportedAudioCodec};
use symphonia::core::common::FourCc;
use symphonia::core::errors::{Error, Result};
use symphonia::core::packet::PacketRef;

pub const CODEC_ID_AMR_NB: AudioCodecId = AudioCodecId::new(FourCc::new(*b"samr"));
pub const RATE: u32 = 8_000;
pub const FRAME: usize = amr_nb::L_FRAME;
pub const MAGIC: &[u8] = amr_nb::rfc4867::STORAGE_MAGIC;
pub const WIDEBAND_MAGIC: &[u8] = b"#!AMR-WB\n";
pub const WIDEBAND_REFUSAL: &str = "the sound is AMR-WB (wideband AMR), which Kimoyo does not decode while patents on it are still in force; AMR-NB, the narrowband AMR of most phone recordings, is decoded";

const FRAME_BYTES: [usize; 16] = [13, 14, 16, 18, 20, 21, 27, 32, 6, 0, 0, 0, 0, 0, 0, 1];
const MAX_FRAMES: usize = 64;

const SUPPORTED: &[SupportedAudioCodec] = &[SupportedAudioCodec {
    id: CODEC_ID_AMR_NB,
    info: CodecInfo {
        short_name: "amr_nb",
        long_name: "AMR-NB (Adaptive Multi-Rate narrowband)",
        profiles: &[],
    },
}];

pub fn frame_bytes(header: u8) -> Option<usize> {
    let size = FRAME_BYTES[usize::from((header >> 3) & 15)];
    (size > 0 && header & 0x83 == 0).then_some(size)
}

pub struct AmrNbDecoder {
    params: AudioCodecParameters,
    decoder: amr_nb::Decoder,
    buffer: AudioBuffer<i16>,
    capacity: usize,
    storage: Vec<u8>,
}

fn mono(capacity: usize) -> AudioBuffer<i16> {
    AudioBuffer::new(
        AudioSpec::new(RATE, Channels::Positioned(Position::FRONT_CENTER)),
        capacity,
    )
}

impl AmrNbDecoder {
    fn decode_packet(&mut self, data: &[u8]) -> Result<()> {
        self.storage.clear();
        self.storage.extend_from_slice(MAGIC);
        self.storage.extend_from_slice(data);
        let frames = amr_nb::rfc4867::read_storage(&self.storage)
            .map_err(|_| Error::DecodeError("amr: the packet is damaged"))?;
        let mut pcm: Vec<[i16; FRAME]> = Vec::new();
        for frame in frames {
            let frame = match frame {
                Ok(frame) => frame,
                Err(amr_nb::rfc4867::Error::Truncated) => break,
                Err(_) => amr_nb::rfc4867::Frame::no_data(),
            };
            let mut out = [0i16; FRAME];
            self.decoder
                .decode(frame.frame_type, frame.mode, &frame.bits, &mut out);
            pcm.push(out);
        }
        let needed = pcm.len() * FRAME;
        if needed > self.capacity {
            self.capacity = needed;
            self.buffer = mono(needed);
        }
        self.buffer.clear();
        self.buffer.render_uninit(Some(needed));
        let plane = self
            .buffer
            .plane_mut(0)
            .ok_or(Error::DecodeError("amr: missing channel"))?;
        for (slot, frame) in plane.as_chunks_mut::<FRAME>().0.iter_mut().zip(&pcm) {
            slot.copy_from_slice(frame);
        }
        Ok(())
    }
}

impl AudioDecoder for AmrNbDecoder {
    fn reset(&mut self) {
        self.decoder = amr_nb::Decoder::new();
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

impl RegisterableAudioDecoder for AmrNbDecoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        _options: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>> {
        let capacity = params
            .max_frames_per_packet
            .map_or(FRAME * MAX_FRAMES, |frames| (frames as usize).max(FRAME));
        Ok(Box::new(Self {
            params: params.clone(),
            decoder: amr_nb::Decoder::new(),
            buffer: mono(capacity),
            capacity,
            storage: Vec::new(),
        }))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        SUPPORTED
    }
}
