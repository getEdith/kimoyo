#[derive(Debug, Clone)]
pub enum PixelData {
    U8(Vec<u8>),
    U16(Vec<u16>),
}

impl PixelData {
    pub fn as_u8(&self) -> Option<&[u8]> {
        match self {
            PixelData::U8(v) => Some(v),
            PixelData::U16(_) => None,
        }
    }

    pub fn as_u16(&self) -> Option<&[u16]> {
        match self {
            PixelData::U16(v) => Some(v),
            PixelData::U8(_) => None,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            PixelData::U8(v) => v.len(),
            PixelData::U16(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

pub trait Pixel: Copy + Clone + Default + Send + Sync + Sized + 'static {
    fn from_i32_clamped(val: i32, bit_depth: u8) -> Self;

    fn to_i32(self) -> i32;

    fn zero() -> Self;

    const BITS: u32;

    fn extract_slice(data: &PixelData) -> &[Self];

    fn extract_slice_mut(data: &mut PixelData) -> &mut [Self];

    fn wrap_vec(v: Vec<Self>) -> PixelData;

    fn picture_planes(
        p: &crate::tools::media::h265_decoder::dpb::PicturePlanes,
    ) -> &[crate::tools::media::h265_decoder::shared::SharedTable<Self>; 3];

    fn wrap_planes(
        p: [crate::tools::media::h265_decoder::shared::SharedTable<Self>; 3],
    ) -> crate::tools::media::h265_decoder::dpb::PicturePlanes;
}

impl Pixel for u8 {
    const BITS: u32 = 8;

    #[inline(always)]
    fn from_i32_clamped(val: i32, _bit_depth: u8) -> Self {
        val.clamp(0, 255) as u8
    }

    #[inline(always)]
    fn to_i32(self) -> i32 {
        self as i32
    }

    #[inline(always)]
    fn zero() -> Self {
        0
    }

    #[inline(always)]
    fn extract_slice(data: &PixelData) -> &[Self] {
        match data {
            PixelData::U8(v) => v,
            PixelData::U16(_) => panic!("PixelData::U16 accessed as u8"),
        }
    }

    #[inline(always)]
    fn extract_slice_mut(data: &mut PixelData) -> &mut [Self] {
        match data {
            PixelData::U8(v) => v,
            PixelData::U16(_) => panic!("PixelData::U16 accessed as u8"),
        }
    }

    #[inline(always)]
    fn wrap_vec(v: Vec<Self>) -> PixelData {
        PixelData::U8(v)
    }

    #[inline(always)]
    fn picture_planes(
        p: &crate::tools::media::h265_decoder::dpb::PicturePlanes,
    ) -> &[crate::tools::media::h265_decoder::shared::SharedTable<Self>; 3] {
        match p {
            crate::tools::media::h265_decoder::dpb::PicturePlanes::U8(planes) => planes,
            crate::tools::media::h265_decoder::dpb::PicturePlanes::U16(_) => {
                panic!("picture planes accessed as u8")
            }
        }
    }

    #[inline(always)]
    fn wrap_planes(
        p: [crate::tools::media::h265_decoder::shared::SharedTable<Self>; 3],
    ) -> crate::tools::media::h265_decoder::dpb::PicturePlanes {
        crate::tools::media::h265_decoder::dpb::PicturePlanes::U8(p)
    }
}

impl Pixel for u16 {
    const BITS: u32 = 16;

    #[inline(always)]
    fn from_i32_clamped(val: i32, bit_depth: u8) -> Self {
        let max = (1i32 << bit_depth) - 1;
        val.clamp(0, max) as u16
    }

    #[inline(always)]
    fn to_i32(self) -> i32 {
        self as i32
    }

    #[inline(always)]
    fn zero() -> Self {
        0
    }

    #[inline(always)]
    fn extract_slice(data: &PixelData) -> &[Self] {
        match data {
            PixelData::U16(v) => v,
            PixelData::U8(_) => panic!("PixelData::U8 accessed as u16"),
        }
    }

    #[inline(always)]
    fn extract_slice_mut(data: &mut PixelData) -> &mut [Self] {
        match data {
            PixelData::U16(v) => v,
            PixelData::U8(_) => panic!("PixelData::U8 accessed as u16"),
        }
    }

    #[inline(always)]
    fn wrap_vec(v: Vec<Self>) -> PixelData {
        PixelData::U16(v)
    }

    #[inline(always)]
    fn picture_planes(
        p: &crate::tools::media::h265_decoder::dpb::PicturePlanes,
    ) -> &[crate::tools::media::h265_decoder::shared::SharedTable<Self>; 3] {
        match p {
            crate::tools::media::h265_decoder::dpb::PicturePlanes::U16(planes) => planes,
            crate::tools::media::h265_decoder::dpb::PicturePlanes::U8(_) => {
                panic!("picture planes accessed as u16")
            }
        }
    }

    #[inline(always)]
    fn wrap_planes(
        p: [crate::tools::media::h265_decoder::shared::SharedTable<Self>; 3],
    ) -> crate::tools::media::h265_decoder::dpb::PicturePlanes {
        crate::tools::media::h265_decoder::dpb::PicturePlanes::U16(p)
    }
}

#[inline(always)]
pub fn max_pixel_val(bit_depth: u8) -> i32 {
    (1i32 << bit_depth) - 1
}

#[inline(always)]
pub fn default_ref_sample(bit_depth: u8) -> i32 {
    1i32 << (bit_depth - 1)
}

#[inline(always)]
pub fn mc_shift(bit_depth: u8) -> u8 {
    14 - bit_depth
}

#[inline(always)]
pub fn mc_offset(bit_depth: u8) -> i32 {
    1i32 << (mc_shift(bit_depth) - 1)
}

#[inline(always)]
pub fn bipred_shift(bit_depth: u8) -> u8 {
    14 - bit_depth + 1
}

#[inline(always)]
pub fn bipred_offset(bit_depth: u8) -> i32 {
    1i32 << (bipred_shift(bit_depth) - 1)
}
