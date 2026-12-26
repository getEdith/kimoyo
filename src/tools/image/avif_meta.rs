use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;

fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

fn corrupt(what: &str) -> anyhow::Error {
    unsupported(format!("the AVIF file is damaged: {what}"))
}

#[derive(Clone, Copy)]
struct Item {
    kind: [u8; 4],
    start: usize,
    body: usize,
    end: usize,
}

fn children(data: &[u8], mut at: usize, end: usize) -> Result<Vec<Item>> {
    if at > end {
        return Err(corrupt("a box is cut off"));
    }
    let mut found = Vec::new();
    while at < end {
        let size = read_uint(data, at, 4)?;
        let kind: [u8; 4] = data
            .get(at + 4..at + 8)
            .and_then(|kind| kind.try_into().ok())
            .ok_or_else(|| corrupt("a box header is cut off"))?;
        let (size, header) = match size {
            0 => ((end - at) as u64, 8),
            1 => (read_uint(data, at + 8, 8)?, 16),
            size => (size, 8),
        };
        let size = usize::try_from(size).map_err(|_| corrupt("a box is too large"))?;
        if size < header || size > end - at {
            return Err(corrupt("a box runs past its parent"));
        }
        found.push(Item {
            kind,
            start: at,
            body: at + header,
            end: at + size,
        });
        at += size;
    }
    Ok(found)
}

fn read_uint(data: &[u8], at: usize, width: usize) -> Result<u64> {
    let bytes = data
        .get(at..at + width)
        .ok_or_else(|| corrupt("a field is cut off"))?;
    Ok(bytes
        .iter()
        .fold(0u64, |value, byte| (value << 8) | u64::from(*byte)))
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    end: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], at: usize, end: usize) -> Self {
        Self { data, at, end }
    }

    fn uint(&mut self, width: usize) -> Result<u64> {
        if self.at + width > self.end {
            return Err(corrupt("a field is cut off"));
        }
        let value = read_uint(self.data, self.at, width)?;
        self.at += width;
        Ok(value)
    }

    fn skip(&mut self, count: usize) -> Result<()> {
        self.bytes(count).map(|_| ())
    }

    fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        let slice = self
            .data
            .get(self.at..self.at + count)
            .filter(|_| self.at + count <= self.end)
            .ok_or_else(|| corrupt("a field is cut off"))?;
        self.at += count;
        Ok(slice)
    }

    fn string(&mut self) -> Result<&'a [u8]> {
        let rest = self
            .data
            .get(self.at..self.end)
            .ok_or_else(|| corrupt("a string is cut off"))?;
        let length = rest
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(rest.len());
        let text = &rest[..length];
        self.at += (length + 1).min(rest.len());
        Ok(text)
    }
}

fn wrap(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out
}

fn push_uint(out: &mut Vec<u8>, value: u64, width: usize) {
    for index in (0..width).rev() {
        out.push((value >> (index * 8)) as u8);
    }
}

fn metadata_items(data: &[u8], iinf: Item) -> Result<(BTreeSet<u32>, Vec<Item>, u8)> {
    let version = *data
        .get(iinf.body)
        .ok_or_else(|| corrupt("iinf is empty"))?;
    let skip = if version == 0 { 6 } else { 8 };
    let entries = children(data, iinf.body + skip, iinf.end)?;
    let mut metadata = BTreeSet::new();
    for entry in &entries {
        if &entry.kind != b"infe" {
            continue;
        }
        let mut reader = Reader::new(data, entry.body, entry.end);
        let infe_version = reader.uint(1)?;
        reader.skip(3)?;
        if infe_version < 2 {
            continue;
        }
        let id = reader.uint(if infe_version == 2 { 2 } else { 4 })? as u32;
        reader.skip(2)?;
        let kind = reader.bytes(4)?;
        reader.string()?;
        let content_type = if kind == b"mime" {
            String::from_utf8_lossy(reader.string()?).to_ascii_lowercase()
        } else {
            String::new()
        };
        if kind == b"Exif"
            || (kind == b"mime" && (content_type.contains("xmp") || content_type.contains("rdf")))
        {
            metadata.insert(id);
        }
    }
    Ok((metadata, entries, version))
}

struct Location {
    id: u32,
    method: u16,
    extents: Vec<(u64, u64)>,
}

struct Iloc {
    version: u8,
    items: Vec<Location>,
}

fn parse_iloc(data: &[u8], iloc: Item) -> Result<Iloc> {
    let mut reader = Reader::new(data, iloc.body, iloc.end);
    let version = reader.uint(1)? as u8;
    reader.skip(3)?;
    let sizes = reader.uint(2)?;
    let offset_size = ((sizes >> 12) & 15) as usize;
    let length_size = ((sizes >> 8) & 15) as usize;
    let base_size = ((sizes >> 4) & 15) as usize;
    let index_size = if version >= 1 {
        (sizes & 15) as usize
    } else {
        0
    };
    let count = reader.uint(if version < 2 { 2 } else { 4 })?;
    let mut items = Vec::new();
    for _ in 0..count {
        let id = reader.uint(if version < 2 { 2 } else { 4 })? as u32;
        let method = if version >= 1 {
            (reader.uint(2)? & 15) as u16
        } else {
            0
        };
        if reader.uint(2)? != 0 {
            return Err(unsupported(
                "this AVIF file keeps image data in another file, which is not supported",
            ));
        }
        let base = reader.uint(base_size)?;
        let extent_count = reader.uint(2)?;
        let mut extents = Vec::new();
        for _ in 0..extent_count {
            reader.skip(index_size)?;
            let offset = reader.uint(offset_size)?;
            let length = reader.uint(length_size)?;
            let offset = base
                .checked_add(offset)
                .ok_or_else(|| corrupt("an item offset is too large"))?;
            extents.push((offset, length));
        }
        items.push(Location {
            id,
            method,
            extents,
        });
    }
    Ok(Iloc { version, items })
}

fn rebuild_iinf(
    data: &[u8],
    iinf: Item,
    entries: &[Item],
    version: u8,
    drop_ids: &BTreeSet<u32>,
) -> Result<Vec<u8>> {
    let mut kept = Vec::new();
    for entry in entries {
        let mut reader = Reader::new(data, entry.body, entry.end);
        let infe_version = reader.uint(1)?;
        reader.skip(3)?;
        let id = if infe_version >= 2 {
            reader.uint(if infe_version == 2 { 2 } else { 4 })? as u32
        } else {
            u32::MAX
        };
        if &entry.kind == b"infe" && drop_ids.contains(&id) {
            continue;
        }
        kept.push(&data[entry.start..entry.end]);
    }
    let mut body = data[iinf.body..iinf.body + 4].to_vec();
    push_uint(
        &mut body,
        kept.len() as u64,
        if version == 0 { 2 } else { 4 },
    );
    for entry in kept {
        body.extend_from_slice(entry);
    }
    Ok(wrap(*b"iinf", &body))
}

fn rebuild_iref(data: &[u8], iref: Item, drop_ids: &BTreeSet<u32>) -> Result<Option<Vec<u8>>> {
    let version = *data
        .get(iref.body)
        .ok_or_else(|| corrupt("iref is empty"))?;
    let width = if version == 0 { 2 } else { 4 };
    let mut body = data[iref.body..iref.body + 4].to_vec();
    let mut any = false;
    for reference in children(data, iref.body + 4, iref.end)? {
        let mut reader = Reader::new(data, reference.body, reference.end);
        let from = reader.uint(width)? as u32;
        let count = reader.uint(2)?;
        let mut targets = Vec::new();
        for _ in 0..count {
            let to = reader.uint(width)? as u32;
            if !drop_ids.contains(&to) {
                targets.push(to);
            }
        }
        if drop_ids.contains(&from) || targets.is_empty() {
            continue;
        }
        let mut inner = Vec::new();
        push_uint(&mut inner, u64::from(from), width);
        push_uint(&mut inner, targets.len() as u64, 2);
        for to in targets {
            push_uint(&mut inner, u64::from(to), width);
        }
        body.extend_from_slice(&wrap(reference.kind, &inner));
        any = true;
    }
    Ok(any.then(|| wrap(*b"iref", &body)))
}

fn is_icc(data: &[u8], property: Item) -> bool {
    &property.kind == b"colr"
        && matches!(
            data.get(property.body..property.body + 4),
            Some(b"prof" | b"rICC")
        )
}

fn rebuild_iprp(
    data: &[u8],
    iprp: Item,
    drop_ids: &BTreeSet<u32>,
    strip_icc: bool,
) -> Result<Vec<u8>> {
    let parts = children(data, iprp.body, iprp.end)?;
    let mut renumber: BTreeMap<u64, u64> = BTreeMap::new();
    let mut body = Vec::new();
    for part in &parts {
        if &part.kind != b"ipco" {
            continue;
        }
        let mut ipco = Vec::new();
        let mut next = 1;
        for (index, property) in children(data, part.body, part.end)?.into_iter().enumerate() {
            if strip_icc && is_icc(data, property) {
                continue;
            }
            renumber.insert(index as u64 + 1, next);
            next += 1;
            ipco.extend_from_slice(&data[property.start..property.end]);
        }
        body.extend_from_slice(&wrap(*b"ipco", &ipco));
    }
    for part in &parts {
        match &part.kind {
            b"ipco" => {}
            b"ipma" => {
                let mut reader = Reader::new(data, part.body, part.end);
                let version = reader.uint(1)?;
                let flags = reader.uint(3)?;
                let wide = flags & 1 == 1;
                let id_width = if version < 1 { 2 } else { 4 };
                let count = reader.uint(4)?;
                let mut entries = Vec::new();
                for _ in 0..count {
                    let id = reader.uint(id_width)? as u32;
                    let associations = reader.uint(1)?;
                    let mut kept = Vec::new();
                    for _ in 0..associations {
                        let raw = reader.uint(if wide { 2 } else { 1 })?;
                        let (essential, index) = if wide {
                            (raw & 0x8000, raw & 0x7fff)
                        } else {
                            (raw & 0x80, raw & 0x7f)
                        };
                        if index == 0 {
                            kept.push(raw);
                        } else if let Some(new) = renumber.get(&index) {
                            kept.push(essential | new);
                        }
                    }
                    if !drop_ids.contains(&id) {
                        entries.push((id, kept));
                    }
                }
                let mut ipma = data[part.body..part.body + 4].to_vec();
                push_uint(&mut ipma, entries.len() as u64, 4);
                for (id, kept) in entries {
                    push_uint(&mut ipma, u64::from(id), id_width);
                    push_uint(&mut ipma, kept.len() as u64, 1);
                    for raw in kept {
                        push_uint(&mut ipma, raw, if wide { 2 } else { 1 });
                    }
                }
                body.extend_from_slice(&wrap(*b"ipma", &ipma));
            }
            _ => body.extend_from_slice(&data[part.start..part.end]),
        }
    }
    Ok(wrap(*b"iprp", &body))
}

fn build_iloc(iloc: &Iloc, offsets: &BTreeMap<u32, Vec<(u64, u64)>>, wide: bool) -> Vec<u8> {
    let width = if wide { 8 } else { 4 };
    let mut body = vec![iloc.version, 0, 0, 0];
    let sizes = ((width as u64) << 12) | ((width as u64) << 8);
    push_uint(&mut body, sizes, 2);
    let id_width = if iloc.version < 2 { 2 } else { 4 };
    let kept: Vec<&Location> = iloc
        .items
        .iter()
        .filter(|item| offsets.contains_key(&item.id))
        .collect();
    push_uint(&mut body, kept.len() as u64, id_width);
    for item in kept {
        push_uint(&mut body, u64::from(item.id), id_width);
        if iloc.version >= 1 {
            push_uint(&mut body, u64::from(item.method), 2);
        }
        push_uint(&mut body, 0, 2);
        let extents = offsets.get(&item.id).map(Vec::as_slice).unwrap_or_default();
        push_uint(&mut body, extents.len() as u64, 2);
        for (offset, length) in extents {
            push_uint(&mut body, *offset, width);
            push_uint(&mut body, *length, width);
        }
    }
    wrap(*b"iloc", &body)
}

pub fn strip(data: &[u8], keep_icc: bool) -> Result<Vec<u8>> {
    let top = children(data, 0, data.len())?;
    if top.iter().any(|item| &item.kind == b"moov") {
        return Err(unsupported(
            "metadata cannot be removed from animated AVIF sequences yet; convert them to GIF first",
        ));
    }
    let meta = *top
        .iter()
        .find(|item| &item.kind == b"meta")
        .ok_or_else(|| corrupt("it has no meta box"))?;
    let parts = children(data, meta.body + 4, meta.end)?;
    let find = |kind: &[u8; 4]| parts.iter().copied().find(|part| &part.kind == kind);
    let iinf = find(b"iinf").ok_or_else(|| corrupt("it has no item list"))?;
    let iloc_box = find(b"iloc").ok_or_else(|| corrupt("it has no item locations"))?;
    let (metadata, entries, iinf_version) = metadata_items(data, iinf)?;
    let has_icc = find(b"iprp").is_some_and(|iprp| {
        children(data, iprp.body, iprp.end)
            .ok()
            .into_iter()
            .flatten()
            .filter(|part| &part.kind == b"ipco")
            .filter_map(|ipco| children(data, ipco.body, ipco.end).ok())
            .flatten()
            .any(|property| is_icc(data, property))
    });
    let stray = top
        .iter()
        .any(|item| matches!(&item.kind, b"free" | b"skip" | b"uuid"));
    if metadata.is_empty() && (keep_icc || !has_icc) && !stray {
        return Ok(data.to_vec());
    }
    let iloc = parse_iloc(data, iloc_box)?;
    if iloc.items.iter().any(|item| item.method > 1) {
        return Err(unsupported(
            "this AVIF file builds items from other items, which metadata removal does not support",
        ));
    }
    let idat = find(b"idat");
    let mut idat_bytes = idat.map(|idat| data[idat.body..idat.end].to_vec());
    let mut payload = Vec::new();
    let mut relative: BTreeMap<u32, Vec<(u64, u64)>> = BTreeMap::new();
    for item in &iloc.items {
        let dropped = metadata.contains(&item.id);
        if item.method == 1 {
            if dropped {
                if let Some(bytes) = idat_bytes.as_mut() {
                    for (offset, length) in &item.extents {
                        let start = (*offset as usize).min(bytes.len());
                        let end = start.saturating_add(*length as usize).min(bytes.len());
                        bytes[start..end].fill(0);
                    }
                }
            } else {
                drop(relative.insert(item.id, item.extents.clone()));
            }
            continue;
        }
        if dropped {
            continue;
        }
        let mut placed = Vec::new();
        for (offset, length) in &item.extents {
            let start =
                usize::try_from(*offset).map_err(|_| corrupt("an item offset is too large"))?;
            let length = if *length == 0 {
                data.len().saturating_sub(start)
            } else {
                usize::try_from(*length).map_err(|_| corrupt("an item is too large"))?
            };
            let chunk = data
                .get(start..start.saturating_add(length))
                .ok_or_else(|| corrupt("an item points past the end of the file"))?;
            placed.push((payload.len() as u64, length as u64));
            payload.extend_from_slice(chunk);
        }
        drop(relative.insert(item.id, placed));
    }
    let mut meta_parts: Vec<(bool, Vec<u8>)> = Vec::new();
    for part in &parts {
        match &part.kind {
            b"iinf" => meta_parts.push((
                false,
                rebuild_iinf(data, iinf, &entries, iinf_version, &metadata)?,
            )),
            b"iref" => {
                if let Some(rebuilt) = rebuild_iref(data, *part, &metadata)? {
                    meta_parts.push((false, rebuilt));
                }
            }
            b"iprp" => {
                meta_parts.push((false, rebuild_iprp(data, *part, &metadata, !keep_icc)?));
            }
            b"idat" => meta_parts.push((
                false,
                wrap(*b"idat", idat_bytes.as_deref().unwrap_or_default()),
            )),
            b"iloc" => meta_parts.push((true, Vec::new())),
            _ => meta_parts.push((false, data[part.start..part.end].to_vec())),
        }
    }
    let head: Vec<&Item> = top
        .iter()
        .filter(|item| !matches!(&item.kind, b"meta" | b"mdat" | b"free" | b"skip" | b"uuid"))
        .collect();
    let wide = data.len() as u64 + 64 > u64::from(u32::MAX);
    let assemble = |offsets: &BTreeMap<u32, Vec<(u64, u64)>>| -> Vec<u8> {
        let mut body = data[meta.body..meta.body + 4].to_vec();
        for (is_iloc, bytes) in &meta_parts {
            if *is_iloc {
                body.extend_from_slice(&build_iloc(&iloc, offsets, wide));
            } else {
                body.extend_from_slice(bytes);
            }
        }
        wrap(*b"meta", &body)
    };
    let mut ftyp_first = Vec::new();
    for item in &head {
        ftyp_first.extend_from_slice(&data[item.start..item.end]);
    }
    let draft = assemble(&relative);
    let mdat_header = if payload.len() as u64 + 8 > u64::from(u32::MAX) {
        16
    } else {
        8
    };
    let payload_start = (ftyp_first.len() + draft.len() + mdat_header) as u64;
    let absolute: BTreeMap<u32, Vec<(u64, u64)>> = relative
        .iter()
        .map(|(id, extents)| {
            let method = iloc
                .items
                .iter()
                .find(|item| item.id == *id)
                .map_or(0, |item| item.method);
            let shifted = extents
                .iter()
                .map(|(offset, length)| {
                    if method == 1 {
                        (*offset, *length)
                    } else {
                        (payload_start + offset, *length)
                    }
                })
                .collect();
            (*id, shifted)
        })
        .collect();
    let meta_box = assemble(&absolute);
    let mut out = ftyp_first;
    out.extend_from_slice(&meta_box);
    if mdat_header == 16 {
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(b"mdat");
        out.extend_from_slice(&(payload.len() as u64 + 16).to_be_bytes());
    } else {
        out.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
        out.extend_from_slice(b"mdat");
    }
    out.extend_from_slice(&payload);
    Ok(out)
}

const ALPHA_KINDS: [&[u8]; 2] = [
    b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha",
    b"urn:mpeg:hevc:2015:auxid:1",
];

pub struct Separated {
    pub color: Vec<u8>,
    pub alpha: Vec<u8>,
    pub premultiplied: bool,
}

struct Reference {
    kind: [u8; 4],
    start: usize,
    from: u32,
    to: Vec<u32>,
}

fn references(data: &[u8], iref: Item) -> Result<Vec<Reference>> {
    let width = if read_uint(data, iref.body, 1)? == 0 {
        2
    } else {
        4
    };
    let mut found = Vec::new();
    for item in children(data, iref.body + 4, iref.end)? {
        let mut reader = Reader::new(data, item.body, item.end);
        let from = reader.uint(width)? as u32;
        let count = reader.uint(2)?;
        let to = (0..count)
            .map(|_| Ok(reader.uint(width)? as u32))
            .collect::<Result<_>>()?;
        found.push(Reference {
            kind: item.kind,
            start: item.start,
            from,
            to,
        });
    }
    Ok(found)
}

fn item_properties(data: &[u8], iprp: Item, id: u32) -> Result<Vec<Item>> {
    let parts = children(data, iprp.body, iprp.end)?;
    let mut all = Vec::new();
    for part in parts.iter().filter(|part| &part.kind == b"ipco") {
        all.extend(children(data, part.body, part.end)?);
    }
    let mut found = Vec::new();
    for part in parts.iter().filter(|part| &part.kind == b"ipma") {
        let mut reader = Reader::new(data, part.body, part.end);
        let id_width = if reader.uint(1)? == 0 { 2 } else { 4 };
        let wide = reader.uint(3)? & 1 == 1;
        for _ in 0..reader.uint(4)? {
            let owner = reader.uint(id_width)? as u32;
            for _ in 0..reader.uint(1)? {
                let index = if wide {
                    reader.uint(2)? & 0x7fff
                } else {
                    reader.uint(1)? & 0x7f
                } as usize;
                if owner == id
                    && let Some(property) = index.checked_sub(1).and_then(|at| all.get(at))
                {
                    found.push(*property);
                }
            }
        }
    }
    Ok(found)
}

pub fn separate_alpha(data: &[u8]) -> Result<Option<Separated>> {
    let meta = children(data, 0, data.len())?
        .into_iter()
        .find(|item| &item.kind == b"meta")
        .ok_or_else(|| corrupt("meta is missing"))?;
    let parts = children(data, meta.body + 4, meta.end)?;
    let part = |kind: &[u8; 4]| parts.iter().find(|part| &part.kind == kind).copied();
    let (Some(pitm), Some(iref), Some(iprp)) = (part(b"pitm"), part(b"iref"), part(b"iprp")) else {
        return Ok(None);
    };
    let id_width = if read_uint(data, pitm.body, 1)? == 0 {
        2
    } else {
        4
    };
    let primary = read_uint(data, pitm.body + 4, id_width)? as u32;
    let references = references(data, iref)?;
    let text = |property: &Item| &data[property.body.min(property.end)..property.end];
    for link in &references {
        if &link.kind != b"auxl" || !link.to.contains(&primary) {
            continue;
        }
        let own = item_properties(data, iprp, link.from)?;
        let is_alpha = own.iter().any(|property| {
            &property.kind == b"auxC"
                && ALPHA_KINDS.iter().any(|kind| {
                    text(property)
                        .get(4..)
                        .is_some_and(|name| name.starts_with(kind))
                })
        });
        let turns = |properties: &[Item]| -> Vec<Vec<u8>> {
            properties
                .iter()
                .filter(|property| matches!(&property.kind, b"clap" | b"irot" | b"imir"))
                .map(|property| data[property.start..property.end].to_vec())
                .collect()
        };
        if !is_alpha
            || turns(&own) != turns(&item_properties(data, iprp, primary)?)
            || (id_width == 2 && link.from > 0xffff)
        {
            continue;
        }
        let mut color = data.to_vec();
        color[link.start + 4..link.start + 8].copy_from_slice(b"skip");
        let mut alpha = color.clone();
        let mut id = Vec::new();
        push_uint(&mut id, u64::from(link.from), id_width);
        alpha[pitm.body + 4..pitm.body + 4 + id_width].copy_from_slice(&id);
        let premultiplied = references.iter().any(|other| {
            &other.kind == b"prem" && other.from == primary && other.to.contains(&link.from)
        });
        return Ok(Some(Separated {
            color,
            alpha,
            premultiplied,
        }));
    }
    Ok(None)
}
