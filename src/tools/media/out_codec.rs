use anyhow::Result;

use super::common::invalid;
use super::h264::Clip;
use super::wide_picture::Subsampling;
use crate::spec::{Args, Param, choice};

pub const PRORES_PROFILES: &[&str] = &["422-proxy", "422-lt", "422", "422-hq", "4444"];
pub const BIT_DEPTH: Param = choice(
    "bit_depth",
    "Bits per sample of the encoded video: auto keeps a 10-bit or HDR source (PQ, HLG or BT.2020) at 10 bits with `codec` hevc (Main 10) or prores and writes 8 bits otherwise; 10 needs hevc or prores, which VideoToolbox encodes on macOS; 8 always writes 8 bits. An HDR (PQ or HLG) source written at 8 bits is tone-mapped to SDR (BT.709), noted in the result",
    &["auto", "8", "10"],
)
.default("auto");
pub const PRORES_PROFILE: Param = choice(
    "prores_profile",
    "ProRes flavour with `codec` prores (default 422-hq)",
    PRORES_PROFILES,
)
.optional();
pub const RECODE_CODEC: Param = choice(
    "codec",
    "Video codec of the re-encoded video: auto writes HEVC Main 10 through VideoToolbox on macOS for a 10-bit or HDR source (PQ, HLG or BT.2020) or with `bit_depth` 10, and H.264 otherwise (on other systems the video is H.264); every 8-bit output of a PQ or HLG source is tone-mapped to SDR (BT.709), noted in the result; hevc (MP4 or MOV) and prores (MOV) are encoded by Apple's VideoToolbox and work only on macOS",
    &["auto", "h264", "hevc", "prores"],
)
.default("auto");

pub struct Encoding {
    pub codec: Codec,
    pub depth: u8,
    pub warnings: Vec<String>,
}

impl Encoding {
    pub fn choose(
        args: &Args,
        clips: &[&Clip],
        (width, height): (usize, usize),
        ext: &str,
    ) -> Result<Self> {
        let requested = Codec::from_args(args)?;
        let wide = clips.iter().copied().find(|clip| clip.wide());
        let bit_depth = args.opt_str("bit_depth").unwrap_or("auto");
        let codec = match (args.opt_str("codec").unwrap_or("auto"), bit_depth) {
            ("auto", "10") => Codec::Hevc,
            ("auto", "auto") if wide.is_some() && Codec::Hevc.require(width, height).is_ok() => {
                Codec::Hevc
            }
            _ => requested,
        };
        let depth = codec.bit_depth(args, wide.is_some())?;
        codec.check_container(ext)?;
        codec.require(width, height)?;
        let hdr = clips
            .iter()
            .copied()
            .find(|clip| super::tonemap::is_hdr(clip.signal.transfer));
        let warnings = hdr
            .or_else(|| wide.filter(|_| bit_depth == "auto"))
            .filter(|_| depth == 8)
            .map(|clip| narrowed(clip, codec))
            .into_iter()
            .collect();
        Ok(Self {
            codec,
            depth,
            warnings,
        })
    }

    pub fn describe(&self, mut facts: serde_json::Value) -> serde_json::Value {
        facts["video_codec"] = serde_json::json!(self.codec.name(self.depth));
        facts["bit_depth"] = serde_json::json!(self.depth);
        if !self.warnings.is_empty() {
            facts["warnings"] = serde_json::json!(self.warnings);
        }
        facts
    }
}

pub fn reencode_only(args: &Args, how: &str) -> Result<()> {
    let set = [("codec", "auto"), ("bit_depth", "auto")]
        .into_iter()
        .find(|(name, auto)| args.opt_str(name).is_some_and(|value| value != *auto))
        .map(|(name, _)| name)
        .or_else(|| args.opt_str("prores_profile").map(|_| "prores_profile"));
    match set {
        Some(name) => Err(invalid(format!(
            "`{name}` applies only when the video is re-encoded; {how}"
        ))),
        None => Ok(()),
    }
}

pub fn tone_mapped(clip: &Clip, codec: &str) -> Option<String> {
    let source = match clip.signal.transfer {
        16 => "PQ",
        18 => "HLG",
        _ => return None,
    };
    Some(format!(
        "the source is an HDR ({source}) video and {codec} is written at 8 bits, so the picture was tone-mapped to SDR (BT.709) and its HDR metadata was dropped"
    ))
}

pub fn with_warning(mut facts: serde_json::Value, warning: Option<String>) -> serde_json::Value {
    if let Some(warning) = warning {
        facts["warnings"] = serde_json::json!([warning]);
    }
    facts
}

pub fn narrowed(clip: &Clip, codec: Codec) -> String {
    let codec = codec.short_name();
    let change = tone_mapped(clip, codec).unwrap_or_else(|| {
        let source = if clip.signal.primaries == 9 {
            "a BT.2020".to_owned()
        } else {
            format!("a {}-bit", clip.bit_depth())
        };
        format!(
            "the source is {source} video and {codec} is written at 8 bits, so the picture was narrowed to 8 bits"
        )
    });
    let fix = if cfg!(target_os = "macos") {
        "set `codec` to hevc or prores and leave `bit_depth` at auto to keep 10 bits"
    } else {
        "10-bit HEVC and ProRes are encoded only on macOS"
    };
    format!("{change}; {fix}")
}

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
            super::videotoolbox::support(self, (width, height), 8, false).map_err(|error| {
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

    pub fn require_hardware(self, (width, height): (usize, usize), depth: u8) -> Result<()> {
        let name = self.name(depth);
        #[cfg(target_os = "macos")]
        {
            super::videotoolbox::support(self, (width, height), depth, true).map_err(|error| {
                invalid(format!(
                    "`require_hardware`: this Mac has no hardware encoder for {name} at {width}x{height}: {error:#}"
                ))
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (width, height);
            Err(invalid(format!(
                "`require_hardware`: Kimoyo uses hardware encoders for {name} only on macOS, not on {}",
                std::env::consts::OS
            )))
        }
    }
}
