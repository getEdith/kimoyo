use symphonia::core::audio::{
    AsGenericAudioBufferRef, Audio, AudioBuffer, AudioMut, AudioSpec, Channels,
    GenericAudioBufferRef,
};
use symphonia::core::errors::{Error, Result};

pub struct Planar {
    buffer: AudioBuffer<f32>,
}

impl Default for Planar {
    fn default() -> Self {
        Self {
            buffer: AudioBuffer::new(AudioSpec::new(48_000, Channels::Discrete(1)), 0),
        }
    }
}

impl Planar {
    pub fn clear(&mut self) {
        self.buffer.clear();
    }

    pub fn push<P: AsRef<[f32]>>(&mut self, rate: u32, planes: &[P]) -> Result<()> {
        let frames = planes
            .iter()
            .map(|plane| plane.as_ref().len())
            .min()
            .unwrap_or(0);
        if frames == 0 {
            return Ok(());
        }
        let count = u16::try_from(planes.len())
            .map_err(|_| Error::Unsupported("too many audio channels"))?;
        let spec = AudioSpec::new(rate, Channels::Discrete(count));
        if self.buffer.spec() != &spec {
            if self.buffer.frames() > 0 {
                return Err(Error::DecodeError(
                    "the channel layout changes within a packet",
                ));
            }
            self.buffer = AudioBuffer::new(spec, frames.max(1536));
        }
        let start = self.buffer.frames();
        self.buffer.grow_capacity(start + frames);
        self.buffer.render_uninit(Some(frames));
        for (index, plane) in planes.iter().enumerate() {
            let target = self
                .buffer
                .plane_mut(index)
                .ok_or(Error::DecodeError("missing audio channel"))?;
            target[start..start + frames].copy_from_slice(&plane.as_ref()[..frames]);
        }
        Ok(())
    }

    pub fn audio(&self) -> GenericAudioBufferRef<'_> {
        self.buffer.as_generic_audio_buffer_ref()
    }
}
