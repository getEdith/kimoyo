use anyhow::Result;

use super::common::invalid;
use super::wide_picture::Subsampling;
use crate::spec::{Args, Param, choice};

pub const PRORES_PROFILES: &[&str] = &["422-proxy", "422-lt", "422", "422-hq", "4444"];
pub const BIT_DEPTH: Param = choice(
    "bit_depth",
    "Bits per sample of the encoded video: auto keeps a 10-bit or HDR source (PQ, HLG or BT.2020) at 10 bits with `codec` hevc (Main 10) or prores and writes 8 bits otherwise; 10 needs hevc or prores, which VideoToolbox encodes on macOS; 8 always writes 8 bits",
    &["auto", "8", "10"],
)
.default("auto");

pub fn eight_bit_only(args: &Args, output: &str) -> Result<()> {
    if args.opt_str("bit_depth") == Some("10") {
        return Err(invalid(format!(
            "`bit_depth` 10 is not available for {output}, which Kimoyo writes at 8 bits; use `codec` hevc or prores in MP4 or MOV on macOS for 10-bit video"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProRes {
    Proxy,
    Lt,
    Standard,
    Hq,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    H264,
    Hevc,
    ProRes(ProRes),
}

impl Codec {
    pub fn from_args(args: &Args) -> Result<Self> {
        let profile = args.opt_str("prores_profile");
        let codec = match args.opt_str("codec") {
            Some("hevc") => Self::Hevc,
            Some("prores") => Self::ProRes(match profile {
                Some("422-proxy") => ProRes::Proxy,
                Some("422-lt") => ProRes::Lt,
                Some("422") => ProRes::Standard,
                Some("4444") => ProRes::Full,
                _ => ProRes::Hq,
            }),
            _ => Self::H264,
        };
        if profile.is_some() && !matches!(codec, Self::ProRes(_)) {
            return Err(invalid("`prores_profile` applies only with `codec` prores"));
        }
        Ok(codec)
    }

    pub const fn fourcc(self) -> [u8; 4] {
        match self {
            Self::H264 => *b"avc1",
            Self::Hevc => *b"hvc1",
            Self::ProRes(ProRes::Proxy) => *b"apco",
            Self::ProRes(ProRes::Lt) => *b"apcs",
            Self::ProRes(ProRes::Standard) => *b"apcn",
            Self::ProRes(ProRes::Hq) => *b"apch",
            Self::ProRes(ProRes::Full) => *b"ap4h",
        }
    }

    pub const fn short_name(self) -> &'static str {
        match self {
            Self::H264 => "H.264",
            Self::Hevc => "HEVC",
            Self::ProRes(ProRes::Proxy) => "ProRes 422 Proxy",
            Self::ProRes(ProRes::Lt) => "ProRes 422 LT",
            Self::ProRes(ProRes::Standard) => "ProRes 422",
            Self::ProRes(ProRes::Hq) => "ProRes 422 HQ",
            Self::ProRes(ProRes::Full) => "ProRes 4444",
        }
    }

    pub const fn name(self, depth: u8) -> &'static str {
        match self {
            Self::H264 => "H.264 High",
            Self::Hevc if depth > 8 => "HEVC Main 10",
            Self::Hevc => "HEVC Main",
            Self::ProRes(_) => self.short_name(),
        }
    }

    pub fn bit_depth(self, args: &Args, wide_source: bool) -> Result<u8> {
        match args.opt_str("bit_depth") {
            Some("8") => Ok(8),
            Some("10") if self == Self::H264 => Err(invalid(
                "`bit_depth` 10 needs `codec` hevc or prores, which VideoToolbox encodes on macOS; Kimoyo writes H.264 at 8 bits",
            )),
            Some("10") => Ok(10),
            _ => Ok(if wide_source && self != Self::H264 {
                10
            } else {
                8
            }),
        }
    }

    pub const fn subsampling(self) -> Subsampling {
        match self {
            Self::H264 | Self::Hevc => Subsampling::Yuv420,
            Self::ProRes(ProRes::Full) => Subsampling::Yuv444,
            Self::ProRes(_) => Subsampling::Yuv422,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::H264 => "H.264",
            Self::Hevc => "HEVC",
            Self::ProRes(ProRes::Proxy) => "Apple ProRes 422 Proxy",
            Self::ProRes(ProRes::Lt) => "Apple ProRes 422 LT",
            Self::ProRes(ProRes::Standard) => "Apple ProRes 422",
            Self::ProRes(ProRes::Hq) => "Apple ProRes 422 HQ",
            Self::ProRes(ProRes::Full) => "Apple ProRes 4444",
        }
    }

    pub const fn is_prores(self) -> bool {
        matches!(self, Self::ProRes(_))
    }

    pub fn check_container(self, ext: &str) -> Result<()> {
        if self.is_prores() && ext != "mov" {
            return Err(invalid(format!(
                "ProRes is written to .mov files, not .{ext}; set `format` to mov or name the output .mov"
            )));
        }
        Ok(())
    }

    pub fn require(self, width: usize, height: usize) -> Result<()> {
        if self == Self::H264 {
            return Ok(());
        }
        let name = self.short_name();
        #[cfg(target_os = "macos")]
        {
            super::videotoolbox::support(self, width, height).map_err(|error| {
                invalid(format!(
                    "{name} is encoded only through Apple's VideoToolbox, and VideoToolbox on this Mac (macOS) cannot encode {name} at {width}x{height}: {error:#}"
                ))
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (width, height);
            Err(invalid(format!(
                "{name} encoding is available only on macOS, through Apple's VideoToolbox; Kimoyo has no software {name} encoder, so it cannot write {name} on {}",
                std::env::consts::OS
            )))
        }
    }
}
