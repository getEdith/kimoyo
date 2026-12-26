use anyhow::{Result, anyhow};

use super::codecs::{Plane, Samples, picture};
use super::h264::{Orient, Picture};
use super::tonemap::Sdr;
use super::wide_ops::Planar;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Depth {
    #[default]
    Eight,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subsampling {
    Yuv420,
    Yuv422,
    Yuv444,
}

impl Subsampling {
    pub const fn chroma(self, width: usize, height: usize) -> (usize, usize) {
        match self {
            Self::Yuv420 => (width.div_ceil(2), height.div_ceil(2)),
            Self::Yuv422 => (width.div_ceil(2), height),
            Self::Yuv444 => (width, height),
        }
    }

    pub const fn factors(self) -> (usize, usize) {
        match self {
            Self::Yuv420 => (2, 2),
            Self::Yuv422 => (2, 1),
            Self::Yuv444 => (1, 1),
        }
    }

    pub fn detect(luma: (usize, usize), chroma: (usize, usize)) -> Option<Self> {
        [Self::Yuv420, Self::Yuv422, Self::Yuv444]
            .into_iter()
            .find(|layout| layout.chroma(luma.0, luma.1) == chroma)
    }
}

const fn wide_plane(samples: &[u16], (width, height): (usize, usize)) -> Plane<'_> {
    Plane {
        samples: Samples::Wide(samples),
        width,
        height,
        stride: width,
    }
}

#[derive(Debug, Clone)]
pub struct WidePicture {
    pub width: usize,
    pub height: usize,
    pub depth: u8,
    pub subsampling: Subsampling,
    pub y: Vec<u16>,
    pub u: Vec<u16>,
    pub v: Vec<u16>,
}

impl WidePicture {
    pub fn new(
        (width, height): (usize, usize),
        depth: u8,
        subsampling: Subsampling,
        [mut y, mut u, mut v]: [Vec<u16>; 3],
    ) -> Result<Self> {
        let (chroma_width, chroma_height) = subsampling.chroma(width, height);
        let chroma = chroma_width * chroma_height;
        if !(9..=16).contains(&depth)
            || y.len() < width * height
            || u.len() < chroma
            || v.len() < chroma
        {
            return Err(anyhow!(
                "internal error: the decoder returned a {width}x{height} {depth}-bit picture with mismatched planes"
            ));
        }
        y.truncate(width * height);
        u.truncate(chroma);
        v.truncate(chroma);
        Ok(Self {
            width,
            height,
            depth,
            subsampling,
            y,
            u,
            v,
        })
    }

    pub const fn chroma(&self) -> (usize, usize) {
        self.subsampling.chroma(self.width, self.height)
    }

    pub fn to_8bit(&self) -> Picture {
        let chroma = self.chroma();
        picture(
            self.width,
            self.height,
            u32::from(self.depth),
            &wide_plane(&self.y, (self.width, self.height)),
            Some((&wide_plane(&self.u, chroma), &wide_plane(&self.v, chroma))),
        )
    }
}

#[derive(Debug, Clone)]
pub enum Image {
    Eight(Picture),
    Wide(WidePicture),
}

impl Image {
    pub fn into_8bit(self) -> Picture {
        match self {
            Self::Eight(picture) => picture,
            Self::Wide(picture) => picture.to_8bit(),
        }
    }

    pub const fn size(&self) -> (usize, usize) {
        match self {
            Self::Eight(picture) => (picture.width, picture.height),
            Self::Wide(picture) => (picture.width, picture.height),
        }
    }
    pub fn into_wide(self, depth: u8, subsampling: Subsampling) -> WidePicture {
        match self {
            Self::Eight(picture) => WidePicture::from_8bit(picture, depth),
            Self::Wide(picture) => picture.deepened(depth),
        }
        .resampled(subsampling)
    }
}

pub type Images = Vec<(Image, usize)>;

pub fn eight(pictures: Vec<(Picture, usize)>) -> Images {
    pictures
        .into_iter()
        .map(|(picture, index)| (Image::Eight(picture), index))
        .collect()
}

pub trait Delivered: Sized + Send {
    const DEPTH: Depth;
    fn fit(image: Image, size: (usize, usize)) -> Result<Self>;
    fn turn(self, orient: Orient) -> Self;
    fn tone_mapped(self, sdr: &Sdr) -> Self;
}

impl Delivered for Picture {
    const DEPTH: Depth = Depth::Eight;

    fn tone_mapped(self, sdr: &Sdr) -> Self {
        sdr.map(self)
    }

    fn fit(image: Image, (width, height): (usize, usize)) -> Result<Self> {
        image.into_8bit().fitted(width, height)
    }

    fn turn(self, orient: Orient) -> Self {
        self.oriented(orient)
    }
}

impl Delivered for Image {
    const DEPTH: Depth = Depth::Full;

    fn tone_mapped(self, sdr: &Sdr) -> Self {
        Self::Eight(sdr.map(self.into_8bit()))
    }

    fn fit(image: Image, (width, height): (usize, usize)) -> Result<Self> {
        image.fitted(width, height)
    }

    fn turn(self, orient: Orient) -> Self {
        self.oriented(orient)
    }
}
