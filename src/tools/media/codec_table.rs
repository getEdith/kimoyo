macro_rules! listed {
    ($word:literal; $first:expr, $last:expr) => {
        concat!($first, " ", $word, " ", $last)
    };
    ($word:literal; $first:expr, $($rest:expr),+) => {
        concat!($first, ", ", $crate::tools::media::codec_table::listed!($word; $($rest),+))
    };
}
pub(crate) use listed;

macro_rules! decoders {
    ($then:ident) => {
        $crate::tools::media::codec_table::$then! {
            "H.264", "H.264", |codec| matches!(&codec, b"avc1" | b"avc3");
            "HEVC", "HEVC (H.265)", |codec| matches!(&codec, b"hvc1" | b"hev1");
            "AV1", "AV1", |codec| &codec == b"av01";
            "VP8", "VP8", |codec| &codec == b"vp08";
            "VP9", "VP9", |codec| &codec == b"vp09";
            "MPEG-1/2", "MPEG-1, MPEG-2", |codec| $crate::tools::media::h264::is_mpeg12(codec);
            "MPEG-4 Part 2", "MPEG-4 Part 2 (Xvid, DivX)", |codec| &codec == b"mp4v";
            "ProRes", "Apple ProRes", |codec| matches!(&codec, b"apco" | b"apcs" | b"apcn" | b"apch" | b"ap4h" | b"ap4x");
            "Motion JPEG", "Motion JPEG", |codec| &codec == b"jpeg";
            "DV", "DV", |codec| $crate::tools::media::h264::is_dv(codec);
            "DVCPRO HD", "DVCPRO HD", |codec| $crate::tools::media::h264::is_dvcpro_hd(codec);
            "uncompressed 4:2:2", "uncompressed 4:2:2 (v210, 2vuy)", |codec| $crate::tools::media::h264::is_uncompressed(codec);
            "FFV1", "FFV1", |codec| &codec == b"FFV1";
            "H.263", "H.263", |codec| $crate::tools::media::h264::is_h263(codec);
            "Theora", "Theora", |codec| &codec == b"theo";
            "Apple Animation", "Apple Animation (QuickTime RLE)", |codec| &codec == b"rle ";
            "PNG", "PNG", |codec| &codec == b"png ";
            "Ut Video", "Ut Video", |codec| $crate::tools::media::lossless::is_ut_video(codec);
            "Cinepak", "Cinepak", |codec| &codec == b"cvid";
            "Microsoft Video 1", "Microsoft Video 1", |codec| &codec == b"cram";
            "Microsoft RLE", "Microsoft RLE", |codec| &codec == b"mrle";
        }
    };
}
pub(crate) use decoders;

macro_rules! containers {
    ($then:ident) => {
        $crate::tools::media::codec_table::$then! {
            "MP4",
            "MOV",
            "M4V",
            "3GP",
            "MKV",
            "WebM",
            "AVI",
            "MPEG-TS",
            "MPEG-PS",
            "Ogg",
            "raw DV",
        }
    };
}
pub(crate) use containers;

macro_rules! short_names {
    ($($short:literal, $long:literal, |$codec:ident| $test:expr;)+) => {
        $crate::tools::media::codec_table::listed!("or"; $($short),+)
    };
}
pub(crate) use short_names;

macro_rules! long_names {
    ($($short:literal, $long:literal, |$codec:ident| $test:expr;)+) => {
        $crate::tools::media::codec_table::listed!("and"; $($long),+)
    };
}
pub(crate) use long_names;

macro_rules! one_of {
    ($($name:literal),+ $(,)?) => {
        $crate::tools::media::codec_table::listed!("or"; $($name),+)
    };
}
pub(crate) use one_of;

#[cfg(test)]
macro_rules! row_names {
    ($($short:literal, $long:literal, |$codec:ident| $test:expr;)+) => {
        [$($short),+]
    };
}
#[cfg(test)]
pub(crate) use row_names;

macro_rules! matching_row {
    ($($short:literal, $long:literal, |$codec:ident| $test:expr;)+) => {
        |codec: [u8; 4]| -> Option<&'static str> {
            $(
                {
                    let $codec = codec;
                    if $test {
                        return Some($short);
                    }
                }
            )+
            None
        }
    };
}
pub(crate) use matching_row;

pub const DECODED: &str = decoders!(long_names);

pub fn decoder_of(codec: [u8; 4]) -> Option<&'static str> {
    (decoders!(matching_row))(codec)
}

const RECOGNISED: &[(&[u8; 4], &str)] = &[
    (b"wvc1", "VC-1 (Windows Media Video 9 Advanced)"),
    (b"wmva", "VC-1 (Windows Media Video 9 Advanced)"),
    (b"wmv3", "VC-1 (Windows Media Video 9)"),
    (b"wmv2", "Windows Media Video 8"),
    (b"wmv1", "Windows Media Video 7"),
    (b"mp41", "Microsoft MPEG-4 v1"),
    (b"mpg4", "Microsoft MPEG-4 v1"),
    (b"mp42", "Microsoft MPEG-4 v2"),
    (b"mp43", "Microsoft MPEG-4 v3 (DivX 3)"),
    (b"div3", "Microsoft MPEG-4 v3 (DivX 3)"),
    (b"div4", "Microsoft MPEG-4 v3 (DivX 3)"),
    (b"svq1", "Sorenson Video"),
    (b"svq3", "Sorenson Video 3"),
    (b"flv1", "Sorenson Spark (Flash Video)"),
    (b"iv31", "Intel Indeo 3"),
    (b"iv32", "Intel Indeo 3"),
    (b"iv41", "Intel Indeo 4"),
    (b"iv50", "Intel Indeo 5"),
    (b"real", "RealVideo"),
    (b"rv10", "RealVideo 1"),
    (b"rv20", "RealVideo 2"),
    (b"rv30", "RealVideo 3"),
    (b"rv40", "RealVideo 4"),
    (b"aprn", "Apple ProRes RAW"),
    (b"aprh", "Apple ProRes RAW HQ"),
    (b"vp30", "On2 VP3"),
    (b"vp31", "On2 VP3"),
    (b"vp50", "On2 VP5"),
    (b"vp60", "On2 VP6"),
    (b"vp61", "On2 VP6"),
    (b"vp62", "On2 VP6"),
    (b"vp6f", "On2 VP6 (Flash)"),
    (b"vp70", "On2 VP7"),
    (b"h261", "H.261"),
    (b"avdn", "Avid DNxHD"),
    (b"avdh", "Avid DNxHR"),
    (b"mjp2", "Motion JPEG 2000"),
    (b"dira", "Dirac"),
    (b"drac", "Dirac"),
    (b"vc-2", "VC-2 (Dirac Pro)"),
    (b"smc ", "Apple Graphics (SMC)"),
    (b"rpza", "Apple Video (Road Pizza)"),
    (b"qdrw", "Apple QuickDraw"),
    (b"8bps", "Apple Planar RGB"),
    (b"tscc", "TechSmith Screen Capture"),
    (b"zmbv", "Zip Motion Blocks Video (DOSBox)"),
    (b"fsv1", "Flash Screen Video"),
    (b"hfyu", "HuffYUV"),
    (b"ffvh", "FFmpeg HuffYUV"),
    (b"lags", "Lagarith"),
    (b"mszh", "LCL (MSZH)"),
    (b"zlib", "LCL (ZLIB)"),
    (b"asv1", "ASUS V1"),
    (b"asv2", "ASUS V2"),
    (b"snow", "Snow"),
    (b"cfhd", "GoPro CineForm"),
    (b"hap1", "Hap"),
    (b"hap5", "Hap Alpha"),
    (b"hapy", "Hap Q"),
    (b"avrn", "Avid Meridian"),
    (b"tga ", "Targa"),
    (b"gif ", "GIF"),
    (b"tiff", "TIFF"),
];

pub fn recognised_name(codec: [u8; 4]) -> Option<&'static str> {
    let lower = codec.map(|byte| byte.to_ascii_lowercase());
    RECOGNISED
        .iter()
        .find(|(tag, _)| **tag == lower)
        .map(|(_, name)| *name)
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::path::Path;

    use super::{DECODED, RECOGNISED, decoder_of, recognised_name};

    const ROWS: &[&str] = &decoders!(row_names);
    const SHORT: &str = decoders!(short_names);

    fn in_order(text: &str, names: &[&str]) -> bool {
        let mut rest = text;
        names.iter().all(|name| match rest.find(name) {
            Some(at) => {
                rest = &rest[at + name.len()..];
                true
            }
            None => false,
        })
    }

    #[test]
    fn every_row_is_listed_in_order_in_the_generated_text() {
        assert!(in_order(SHORT, ROWS), "{SHORT}");
        assert!(
            SHORT.ends_with(&format!(" or {}", ROWS[ROWS.len() - 1])),
            "{SHORT}"
        );
        assert_eq!(DECODED.matches(" and ").count(), 1, "{DECODED}");
        assert!(containers!(one_of).contains(" or "));
    }

    #[test]
    fn every_decodable_fixture_has_a_table_row_and_every_row_has_a_fixture() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let dir = tempfile::tempdir().unwrap();
        let mut seen = std::collections::BTreeSet::new();
        let mut entries: Vec<_> = std::fs::read_dir(&fixtures)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let path = match name.strip_suffix(".gz") {
                Some(inner) => {
                    let mut bytes = Vec::new();
                    flate2::read::GzDecoder::new(std::fs::File::open(&path).unwrap())
                        .read_to_end(&mut bytes)
                        .unwrap();
                    let unpacked = dir.path().join(inner);
                    std::fs::write(&unpacked, bytes).unwrap();
                    unpacked
                }
                None => path,
            };
            if super::super::h264::Clip::open(&path).is_err() {
                continue;
            }
            let movie = super::super::demux::open(&path).unwrap();
            let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
            let row = decoder_of(track.codec);
            assert!(
                row.is_some(),
                "{name} decodes as {:?} but has no row in the decoder table",
                String::from_utf8_lossy(&track.codec)
            );
            seen.extend(row);
        }
        for row in ROWS {
            assert!(seen.contains(row), "no fixture decodes as {row}");
        }
    }

    #[test]
    fn recognised_codecs_are_named_and_never_decodable() {
        for (tag, name) in RECOGNISED {
            assert!(decoder_of(**tag).is_none(), "{name} is also decodable");
            let upper = tag.map(|byte| byte.to_ascii_uppercase());
            assert_eq!(recognised_name(upper), Some(*name));
            assert_eq!(recognised_name(**tag), Some(*name));
        }
        assert_eq!(recognised_name(*b"abcd"), None);
    }

    fn riff(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = kind.to_vec();
        out.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        out.extend_from_slice(body);
        if body.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    fn list(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let mut inner = kind.to_vec();
        inner.extend_from_slice(body);
        riff(*b"LIST", &inner)
    }

    fn vc1_avi(path: &Path) {
        let (width, height) = (64u32, 48u32);
        let mut avih = vec![0u8; 56];
        avih[0..4].copy_from_slice(&66_666u32.to_le_bytes());
        avih[16..20].copy_from_slice(&2u32.to_le_bytes());
        avih[24..28].copy_from_slice(&1u32.to_le_bytes());
        avih[32..36].copy_from_slice(&width.to_le_bytes());
        avih[36..40].copy_from_slice(&height.to_le_bytes());
        let mut strh = b"vidsWVC1".to_vec();
        strh.extend_from_slice(&[0u8; 12]);
        strh.extend_from_slice(&1u32.to_le_bytes());
        strh.extend_from_slice(&15u32.to_le_bytes());
        strh.extend_from_slice(&0u32.to_le_bytes());
        strh.extend_from_slice(&2u32.to_le_bytes());
        strh.extend_from_slice(&[0u8; 20]);
        let mut strf = vec![0u8; 40];
        strf[0..4].copy_from_slice(&40u32.to_le_bytes());
        strf[4..8].copy_from_slice(&width.to_le_bytes());
        strf[8..12].copy_from_slice(&height.to_le_bytes());
        strf[12..14].copy_from_slice(&1u16.to_le_bytes());
        strf[14..16].copy_from_slice(&24u16.to_le_bytes());
        strf[16..20].copy_from_slice(b"WVC1");
        let strl = list(
            *b"strl",
            &[riff(*b"strh", &strh), riff(*b"strf", &strf)].concat(),
        );
        let hdrl = list(*b"hdrl", &[riff(*b"avih", &avih), strl].concat());
        let frame = vec![0x0fu8; 64];
        let movi = list(
            *b"movi",
            &[riff(*b"00dc", &frame), riff(*b"00dc", &frame)].concat(),
        );
        let mut index = Vec::new();
        for (number, offset) in [(0u32, 4u32), (1, 4 + 8 + 64)] {
            index.extend_from_slice(b"00dc");
            index.extend_from_slice(&(if number == 0 { 0x10u32 } else { 0 }).to_le_bytes());
            index.extend_from_slice(&offset.to_le_bytes());
            index.extend_from_slice(&64u32.to_le_bytes());
        }
        let mut body = b"AVI ".to_vec();
        body.extend(hdrl);
        body.extend(movi);
        body.extend(riff(*b"idx1", &index));
        std::fs::write(path, riff(*b"RIFF", &body)).unwrap();
    }

    #[test]
    fn a_recognised_codec_is_named_in_the_refusal_and_the_inspector() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vc1.avi");
        vc1_avi(&path);
        let movie = super::super::demux::open(&path).unwrap();
        let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
        assert_eq!(
            super::super::mp4::codec_name(track.codec),
            "VC-1 (Windows Media Video 9 Advanced)"
        );
        let error = super::super::h264::Clip::open(&path)
            .err()
            .unwrap()
            .to_string();
        assert!(
            error.starts_with("the video is VC-1 (Windows Media Video 9 Advanced) (WVC1), which Kimoyo does not decode; Kimoyo decodes"),
            "{error}"
        );
    }
}
