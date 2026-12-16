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

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::path::Path;

    use super::{DECODED, decoder_of};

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
}
