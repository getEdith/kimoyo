use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use lofty::config::WriteOptions;
use lofty::picture::{Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::items::Timestamp;
use lofty::tag::{Tag, TagType};
use serde_json::{Map, Value, json};

use super::common::same_file;
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, file, flag, int, invalid, out, short, unsupported};
use crate::{aliases, examples, params};

const TEXT_FIELDS: [(&str, &str); 6] = [
    ("title", "Title"),
    ("artist", "Artist"),
    ("album", "Album"),
    ("album_artist", "Album artist"),
    ("genre", "Genre"),
    ("comment", "Comment"),
];
const NUMBER_FIELDS: [&str; 3] = ["year", "track", "track_total"];
const COVER_LIMIT: u64 = 16 * 1024 * 1024;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "audio-tags",
            Category::Media,
            "Read, write or clear the tags of MP3 (ID3v2), M4A/AAC (iTunes), FLAC, Ogg Vorbis, Opus, WAV, AIFF and WavPack files: title, artist, album, year, track, genre, comment and cover art",
            params![
                file("input", "Audio file: MP3, M4A/AAC, FLAC, Ogg Vorbis, Opus, WAV, AIFF, WavPack or APE").pos().streamed(),
                short("title", "Title; an empty string removes it").len(0, 1_000).optional(),
                short("artist", "Artist; an empty string removes it").len(0, 1_000).optional(),
                short("album", "Album; an empty string removes it").len(0, 1_000).optional(),
                short("album_artist", "Album artist; an empty string removes it").len(0, 1_000).optional(),
                short("genre", "Genre; an empty string removes it").len(0, 200).optional(),
                short("comment", "Comment; an empty string removes it").len(0, 4_000).optional(),
                int("year", "Release year; 0 removes it", 0, 9_999).optional(),
                int("track", "Track number; 0 removes it", 0, 9_999).optional(),
                int("track_total", "Number of tracks on the release; 0 removes it", 0, 9_999).optional(),
                file("cover", "JPEG, PNG, GIF or BMP image to embed as the front cover, replacing the current one").optional(),
                flag("remove_cover", "Remove every embedded picture"),
                flag("clear", "Remove every existing tag and picture before writing the given fields"),
                flag("in_place", "Change the input file itself instead of writing a tagged copy"),
                out("Output audio file, or a folder; defaults to a copy named after the input with -tagged"),
            ],
            audio_tags,
        )
        .examples(examples![
            example("Read the tags", r##"{"input":"{wav}"}"##).expect("tags"),
            example("Set title, artist and year", r##"{"input":"{wav}","title":"Morning","artist":"Kimoyo","year":2024,"output":"{out}/tagged.wav"}"##).expect("title: Morning"),
            example("Strip every tag", r##"{"input":"{wav}","clear":true,"output":"{out}/clean.wav"}"##).expect("cleared: true"),
        ])
        .writes()
        .aliases(aliases![
            alias("id3-editor", "Edit the ID3 tags of an MP3"),
            alias("mp3-tag-editor", "Change the title, artist and album of an MP3"),
            alias("music-tagger", "Tag songs with title, artist, album, year and track"),
            alias("audio-metadata-editor", "Edit the metadata of an audio file"),
            alias("id3-tags", "Read or write ID3 tags"),
            alias("add-album-art", "Embed cover art in an audio file"),
            alias("clear-audio-tags", "Remove every tag and picture from an audio file").preset(&[("clear", "true")]),
        ]),
    ]
}

fn read(path: &Path) -> Result<lofty::file::TaggedFile> {
    lofty::read_from_path(path).map_err(|error| {
        unsupported(format!(
            "cannot read the tags of {}: {error}",
            path.display()
        ))
    })
}

fn write_error(path: &Path, error: impl std::fmt::Display) -> anyhow::Error {
    unsupported(format!(
        "cannot write the tags of {}: {error}",
        path.display()
    ))
}

fn tag_name(kind: TagType) -> &'static str {
    match kind {
        TagType::Ape => "APE",
        TagType::Id3v1 => "ID3v1",
        TagType::Id3v2 => "ID3v2",
        TagType::Mp4Ilst => "MP4 ilst",
        TagType::VorbisComments => "Vorbis comments",
        TagType::RiffInfo => "RIFF INFO",
        TagType::AiffText => "AIFF text",
        _ => "other",
    }
}

fn describe(path: &Path) -> Result<Map<String, Value>> {
    let tagged = read(path)?;
    let mut data = Map::new();
    let mut put = |key: &str, value: Value| drop(data.insert(key.to_owned(), value));
    put(
        "tag_types",
        Value::Array(
            tagged
                .tags()
                .iter()
                .map(|tag| json!(tag_name(tag.tag_type())))
                .collect(),
        ),
    );
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let text = |key: ItemKey| -> Value {
        tag.and_then(|tag| tag.get_string(key))
            .map_or(Value::Null, |value| json!(value))
    };
    put("title", text(ItemKey::TrackTitle));
    put("artist", text(ItemKey::TrackArtist));
    put("album", text(ItemKey::AlbumTitle));
    put("album_artist", text(ItemKey::AlbumArtist));
    put("genre", text(ItemKey::Genre));
    put("comment", text(ItemKey::Comment));
    put(
        "year",
        tag.and_then(Accessor::date)
            .map_or(Value::Null, |date| json!(date.year)),
    );
    put(
        "track",
        tag.and_then(Accessor::track)
            .map_or(Value::Null, |track| json!(track)),
    );
    put(
        "track_total",
        tag.and_then(Accessor::track_total)
            .map_or(Value::Null, |total| json!(total)),
    );
    let pictures: Vec<Value> = tagged
        .tags()
        .iter()
        .flat_map(Tag::pictures)
        .map(|picture| {
            json!({
                "type": format!("{:?}", picture.pic_type()),
                "mime": picture.mime_type().map(|mime| mime.as_str().to_owned()),
                "bytes": picture.data().len(),
            })
        })
        .collect();
    put("pictures", Value::Array(pictures));
    Ok(data)
}

pub fn summary(path: &Path) -> Map<String, Value> {
    let Ok(mut data) = describe(path) else {
        return Map::new();
    };
    data.retain(|key, value| {
        key != "tag_types"
            && !value.is_null()
            && value.as_array().is_none_or(|items| !items.is_empty())
    });
    data.into_iter()
        .map(|(key, value)| {
            let text = match value {
                Value::String(text) => text,
                Value::Array(items) => format!("{} embedded", items.len()),
                other => other.to_string(),
            };
            (key, Value::String(text))
        })
        .collect()
}

fn wants_changes(args: &Args) -> bool {
    TEXT_FIELDS
        .iter()
        .any(|(key, _)| args.opt_str(key).is_some())
        || NUMBER_FIELDS.iter().any(|key| args.opt_int(key).is_some())
        || args.opt_path("cover").is_some()
        || args.bool("remove_cover")
        || args.bool("clear")
}

fn cover(args: &Args) -> Result<Option<Picture>> {
    let Some(path) = args.opt_path("cover") else {
        return Ok(None);
    };
    let size = fs::metadata(&path)
        .with_context(|| format!("failed to open {}", path.display()))?
        .len();
    if size > COVER_LIMIT {
        return Err(invalid("`cover` must be at most 16 MB"));
    }
    let mut reader =
        fs::File::open(&path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut picture = Picture::from_reader(&mut reader).map_err(|_| {
        invalid(format!(
            "`cover` must be a JPEG, PNG, GIF, BMP or TIFF image; {} is not",
            path.display()
        ))
    })?;
    picture.set_pic_type(PictureType::CoverFront);
    Ok(Some(picture))
}

fn apply(args: &Args, tag: &mut Tag, picture: Option<Picture>) {
    let keys = [
        ItemKey::TrackTitle,
        ItemKey::TrackArtist,
        ItemKey::AlbumTitle,
        ItemKey::AlbumArtist,
        ItemKey::Genre,
        ItemKey::Comment,
    ];
    for ((name, _), key) in TEXT_FIELDS.iter().zip(keys) {
        match args.opt_str(name) {
            Some("") => tag.remove_key(key),
            Some(value) => drop(tag.insert_text(key, value.to_owned())),
            None => {}
        }
    }
    match args.opt_int("year") {
        Some(0) => tag.remove_date(),
        Some(year) => tag.set_date(Timestamp {
            year: year as u16,
            ..Timestamp::default()
        }),
        None => {}
    }
    match args.opt_int("track") {
        Some(0) => tag.remove_track(),
        Some(track) => tag.set_track(track as u32),
        None => {}
    }
    match args.opt_int("track_total") {
        Some(0) => tag.remove_track_total(),
        Some(total) => tag.set_track_total(total as u32),
        None => {}
    }
    if args.bool("remove_cover") {
        while !tag.pictures().is_empty() {
            drop(tag.remove_picture(0));
        }
    }
    if let Some(picture) = picture {
        tag.remove_picture_type(PictureType::CoverFront);
        tag.remove_picture_type(PictureType::Other);
        tag.push_picture(picture);
    }
}

fn audio_tags(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    if !wants_changes(args) {
        if args.opt_path("output").is_some() || args.bool("in_place") {
            return Err(invalid(
                "give at least one field to change, `cover`, `remove_cover` or `clear`",
            ));
        }
        let data = describe(&input)?;
        return Ok(report(&input, data, None));
    }
    let picture = cover(args)?;
    drop(read(&input)?);
    let target = if args.bool("in_place") {
        if args.opt_path("output").is_some() {
            return Err(invalid("use either `in_place` or `output`, not both"));
        }
        input.clone()
    } else {
        let ext = input
            .extension()
            .map(|ext| ext.to_string_lossy().to_string())
            .unwrap_or_default();
        let target = output::target(args, Some(&input), "audio", "tagged", &ext);
        if same_file(&input, &target) {
            return Err(invalid(
                "`output` must not be the input file; use `in_place` to change it",
            ));
        }
        if let Some(parent) = target
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        fs::copy(&input, &target).with_context(|| {
            format!("failed to copy {} to {}", input.display(), target.display())
        })?;
        target
    };
    let result = write_tags(args, &target, picture);
    if result.is_err() && target != input {
        drop(fs::remove_file(&target));
    }
    result?;
    let data = describe(&target)?;
    Ok(report(&target, data, Some(args.bool("clear"))))
}

fn write_tags(args: &Args, target: &Path, picture: Option<Picture>) -> Result<()> {
    let options = WriteOptions::default();
    if args.bool("clear") {
        let present: Vec<TagType> = read(target)?.tags().iter().map(Tag::tag_type).collect();
        for kind in present {
            kind.remove_from_path(target, options)
                .map_err(|error| write_error(target, error))?;
        }
    }
    let changes_fields = TEXT_FIELDS
        .iter()
        .any(|(key, _)| args.opt_str(key).is_some_and(|value| !value.is_empty()))
        || NUMBER_FIELDS
            .iter()
            .any(|key| args.opt_int(key).is_some_and(|value| value > 0))
        || picture.is_some();
    let tagged = read(target)?;
    let kind = tagged.primary_tag_type();
    let mut tag = match tagged.tag(kind) {
        Some(tag) => tag.clone(),
        None if changes_fields => Tag::new(kind),
        None => {
            if args.bool("remove_cover") {
                for existing in tagged.tags() {
                    let mut stripped = existing.clone();
                    while !stripped.pictures().is_empty() {
                        drop(stripped.remove_picture(0));
                    }
                    stripped
                        .save_to_path(target, options)
                        .map_err(|error| write_error(target, error))?;
                }
            }
            return Ok(());
        }
    };
    apply(args, &mut tag, picture);
    if tag.is_empty() {
        kind.remove_from_path(target, options)
            .map_err(|error| write_error(target, error))?;
        return Ok(());
    }
    tag.save_to_path(target, options)
        .map_err(|error| write_error(target, error))
}

fn report(path: &Path, mut data: Map<String, Value>, cleared: Option<bool>) -> Output {
    let mut lines = vec![format!("file: {}", path.display())];
    for (key, value) in &data {
        let shown = match value {
            Value::Null => continue,
            Value::String(text) => text.clone(),
            Value::Array(items) if items.is_empty() => continue,
            Value::Array(items) => items
                .iter()
                .map(|item| match item {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                })
                .collect::<Vec<_>>()
                .join(", "),
            other => other.to_string(),
        };
        lines.push(format!("{key}: {shown}"));
    }
    if lines.len() == 1 {
        lines.push("tags: none".to_owned());
    }
    let Some(cleared) = cleared else {
        drop(data.insert("file".to_owned(), json!(path.display().to_string())));
        return Output::with(lines.join("\n"), Value::Object(data));
    };
    if cleared {
        lines.push("cleared: true".to_owned());
    }
    drop(data.insert("cleared".to_owned(), json!(cleared)));
    let mut output = Output::written(&[path.to_path_buf()], Value::Null);
    output.text = format!("{}\n{}", output.text, lines[1..].join("\n"));
    if let Some(object) = output.data.as_object_mut() {
        object.extend(data);
    }
    output
}
