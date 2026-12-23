use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use anyhow::{Context, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};
use serde_json::json;

use super::common::{
    invalid, load, multi_targets, number, page_ids, parse_pages, pdf_target, save, selected,
};
use super::draw::{rotation, set_inherited_basics};
use crate::output::Output;
use crate::spec::Args;

#[derive(Debug, Clone, Copy)]
pub struct Pick {
    pub source: usize,
    pub page: u32,
    pub rotate: i64,
}

impl Pick {
    pub fn new(source: usize, page: u32) -> Self {
        Self {
            source,
            page,
            rotate: 0,
        }
    }
}

pub fn assemble(sources: &[Document], picks: &[Pick]) -> Result<Document> {
    let version = sources
        .iter()
        .map(|doc| doc.version.clone())
        .max()
        .unwrap_or_else(|| "1.7".to_owned());
    let mut out = Document::with_version(version);
    let mut next_id = 1;
    let mut chosen: HashMap<(usize, u32), ObjectId> = HashMap::new();
    let mut info = None;
    for (index, source) in sources.iter().enumerate() {
        if !picks.iter().any(|pick| pick.source == index) && index > 0 {
            continue;
        }
        let mut doc = source.clone();
        if index > 0 {
            doc.renumber_objects_with(next_id);
        }
        let pages = doc.get_pages();
        let wanted: BTreeSet<u32> = picks
            .iter()
            .filter(|pick| pick.source == index)
            .map(|pick| pick.page)
            .collect();
        for page in &wanted {
            let id = *pages
                .get(page)
                .with_context(|| format!("page {page} is missing"))?;
            set_inherited_basics(&mut doc, id)?;
        }
        let keep: HashSet<ObjectId> = wanted
            .iter()
            .filter_map(|page| pages.get(page).copied())
            .collect();
        let tree_nodes: Vec<ObjectId> = doc
            .objects
            .iter()
            .filter(|(_, object)| {
                object
                    .as_dict()
                    .is_ok_and(|dict| dict.has_type(b"Pages") || dict.has_type(b"Catalog"))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in tree_nodes {
            drop(doc.objects.remove(&id));
        }
        for id in pages.values() {
            if !keep.contains(id) {
                drop(doc.objects.remove(id));
            }
        }
        if info.is_none() {
            info = doc.trailer.get(b"Info").ok().cloned();
        }
        next_id = doc.max_id.max(next_id) + 1;
        for page in &wanted {
            if let Some(id) = pages.get(page) {
                chosen.insert((index, *page), *id);
            }
        }
        out.objects.extend(doc.objects);
    }
    out.max_id = next_id;
    let pages_id = out.new_object_id();
    let mut used = HashSet::new();
    let originals: HashMap<ObjectId, Dictionary> = chosen
        .values()
        .filter_map(|id| out.get_dictionary(*id).ok().map(|dict| (*id, dict.clone())))
        .collect();
    let mut kids = Vec::with_capacity(picks.len());
    for pick in picks {
        let id = *chosen
            .get(&(pick.source, pick.page))
            .with_context(|| format!("page {} is missing", pick.page))?;
        let mut dict = originals
            .get(&id)
            .context("page object is not a dictionary")?
            .clone();
        let current = dict
            .get(b"Rotate")
            .ok()
            .and_then(|value| number(&out, value))
            .unwrap_or(0.0) as i64;
        let angle = (current + pick.rotate).rem_euclid(360);
        if angle == 0 {
            drop(dict.remove(b"Rotate"));
        } else {
            dict.set("Rotate", Object::Integer(angle));
        }
        dict.set("Parent", Object::Reference(pages_id));
        let target = if used.insert(id) {
            id
        } else {
            out.new_object_id()
        };
        out.objects.insert(target, Object::Dictionary(dict));
        kids.push(Object::Reference(target));
    }
    let count = kids.len() as i64;
    out.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => count,
        }),
    );
    let catalog = out.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    out.trailer.set("Root", catalog);
    if let Some(info) = info {
        out.trailer.set("Info", info);
    }
    Ok(out)
}

fn count(doc: &Document) -> u32 {
    doc.get_pages().len() as u32
}

fn write_picks(
    args: &Args,
    doc: &Document,
    picks: &[Pick],
    suffix: &str,
) -> Result<(PathBuf, usize)> {
    let input = args.path("input")?;
    let mut out = assemble(std::slice::from_ref(doc), picks)?;
    let path = pdf_target(args, &input, suffix);
    save(&mut out, &path)?;
    Ok((path, picks.len()))
}

pub struct Mark {
    pub level: usize,
    pub title: String,
    pub page: u32,
}

pub fn add_outline(doc: &mut Document, marks: &[Mark]) -> Result<()> {
    if marks.is_empty() {
        return Ok(());
    }
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let root = doc.new_object_id();
    let ids: Vec<ObjectId> = marks.iter().map(|_| doc.new_object_id()).collect();
    let mut items = Vec::with_capacity(marks.len());
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); marks.len()];
    let mut top = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (index, mark) in marks.iter().enumerate() {
        while open
            .last()
            .is_some_and(|parent| marks[*parent].level >= mark.level)
        {
            open.pop();
        }
        let parent = open.last().copied();
        let siblings = match parent {
            Some(parent) => &mut kids[parent],
            None => &mut top,
        };
        let page = *pages
            .get(mark.page.saturating_sub(1) as usize)
            .context("a bookmark points past the last page")?;
        let mut item = dictionary! {
            "Title" => lopdf::text_string(&mark.title),
            "Parent" => parent.map_or(root, |parent| ids[parent]),
            "Dest" => vec![Object::Reference(page), Object::Name(b"Fit".to_vec())],
        };
        if let Some(before) = siblings.last().copied() {
            item.set("Prev", ids[before]);
            let before: &mut Dictionary = &mut items[before];
            before.set("Next", ids[index]);
        }
        siblings.push(index);
        items.push(item);
        open.push(index);
    }
    let link = |dict: &mut Dictionary, kids: &[usize]| {
        if let (Some(first), Some(last)) = (kids.first(), kids.last()) {
            dict.set("First", ids[*first]);
            dict.set("Last", ids[*last]);
            dict.set("Count", kids.len() as i64);
        }
    };
    for ((id, mut item), kids) in ids.iter().zip(items).zip(&kids) {
        link(&mut item, kids);
        doc.objects.insert(*id, Object::Dictionary(item));
    }
    let mut outlines = dictionary! { "Type" => "Outlines" };
    link(&mut outlines, &top);
    doc.objects.insert(root, Object::Dictionary(outlines));
    let catalog = doc.catalog_mut().context("the merged PDF has no catalog")?;
    catalog.set("Outlines", root);
    catalog.set("PageMode", "UseOutlines");
    Ok(())
}

pub fn merge(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    if inputs.len() < 2 {
        return Err(invalid("give at least two PDF files to merge"));
    }
    let bookmarks = args.bool("bookmarks");
    let mut docs = Vec::with_capacity(inputs.len());
    let mut picks = Vec::new();
    let mut marks = Vec::new();
    for (index, path) in inputs.iter().enumerate() {
        let doc = load(args, path)?;
        let start = picks.len() as u32;
        let depth = usize::from(bookmarks);
        if bookmarks {
            let title = path
                .file_stem()
                .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
            marks.push(Mark {
                level: 1,
                title,
                page: start + 1,
            });
        }
        for (level, title, page) in super::navigate::outline(&doc) {
            if let Some(page) = page {
                marks.push(Mark {
                    level: level + depth,
                    title,
                    page: start + page,
                });
            }
        }
        picks.extend((1..=count(&doc)).map(|page| Pick::new(index, page)));
        docs.push(doc);
    }
    let mut out = assemble(&docs, &picks)?;
    add_outline(&mut out, &marks)?;
    let first = inputs.first().context("no inputs")?;
    let path = pdf_target(args, first, "merged");
    save(&mut out, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages": picks.len(), "files_merged": inputs.len(), "bookmarks": marks.len() }),
    ))
}

pub fn split(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let total = count(&doc);
    let groups: Vec<Vec<u32>> = match args.str("mode")? {
        "each" => (1..=total).map(|page| vec![page]).collect(),
        "every" => {
            let size = args.uint("size")?;
            (1..=total)
                .collect::<Vec<u32>>()
                .chunks(size as usize)
                .map(<[u32]>::to_vec)
                .collect()
        }
        _ => {
            let spec = args.opt_str("ranges").ok_or_else(|| {
                invalid("mode `ranges` needs `ranges`, like 1-3,4-6,7- (one output file per range)")
            })?;
            spec.split(',')
                .map(|range| parse_pages(range, total))
                .collect::<Result<Vec<_>>>()?
        }
    };
    if groups.len() > 1000 {
        return Err(invalid(format!(
            "this would create {} files; the limit is 1000",
            groups.len()
        )));
    }
    let suffixes: Vec<String> = groups
        .iter()
        .map(|group| match (group.first(), group.last()) {
            (Some(first), Some(last)) if first == last => format!("page-{first}"),
            (Some(first), Some(last)) => format!("pages-{first}-{last}"),
            _ => "part".to_owned(),
        })
        .collect();
    let paths = multi_targets(args, &input, &suffixes, "pdf")?;
    let mut parts = Vec::new();
    for (group, path) in groups.iter().zip(&paths) {
        let picks: Vec<Pick> = group.iter().map(|page| Pick::new(0, *page)).collect();
        let mut out = assemble(std::slice::from_ref(&doc), &picks)?;
        save(&mut out, path)?;
        parts.push(json!({ "path": path.display().to_string(), "pages": group }));
    }
    Ok(Output::written(
        &paths,
        json!({ "files_created": paths.len(), "source_pages": total, "parts": parts }),
    ))
}

pub fn extract(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let pages = parse_pages(args.str("pages")?, count(&doc))?;
    let picks: Vec<Pick> = pages.iter().map(|page| Pick::new(0, *page)).collect();
    let (path, kept) = write_picks(args, &doc, &picks, "extracted")?;
    Ok(Output::written(
        &[path],
        json!({ "pages": kept, "source_pages": count(&doc) }),
    ))
}

pub fn delete(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let total = count(&doc);
    let remove: HashSet<u32> = parse_pages(args.str("pages")?, total)?
        .into_iter()
        .collect();
    let picks: Vec<Pick> = (1..=total)
        .filter(|page| !remove.contains(page))
        .map(|page| Pick::new(0, page))
        .collect();
    if picks.is_empty() {
        return Err(invalid(
            "that would delete every page; a PDF needs at least one page",
        ));
    }
    let (path, kept) = write_picks(args, &doc, &picks, "trimmed")?;
    Ok(Output::written(
        &[path],
        json!({ "pages": kept, "deleted": remove.len() }),
    ))
}

pub fn reorder(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let total = count(&doc);
    let order = parse_pages(args.str("order")?, total)?;
    let mut seen = HashSet::new();
    for page in &order {
        if !seen.insert(*page) {
            return Err(invalid(format!(
                "page {page} appears twice; use pdf-organize to repeat pages"
            )));
        }
    }
    let missing: Vec<String> = (1..=total)
        .filter(|page| !seen.contains(page))
        .map(|page| page.to_string())
        .collect();
    if !missing.is_empty() {
        return Err(invalid(format!(
            "the new order must list every page once; missing: {} (use pdf-organize to drop pages)",
            missing.join(", ")
        )));
    }
    let picks: Vec<Pick> = order.iter().map(|page| Pick::new(0, *page)).collect();
    let (path, kept) = write_picks(args, &doc, &picks, "reordered")?;
    Ok(Output::written(
        &[path],
        json!({ "pages": kept, "order": order }),
    ))
}

pub fn organize(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let total = count(&doc);
    let mut picks = Vec::new();
    for raw in args.str("layout")?.split(',') {
        let item = raw.trim();
        let (range, rotate) = match item.split_once(['r', 'R']) {
            Some((range, angle)) if !range.is_empty() => {
                let angle: i64 = angle.trim().parse().map_err(|_| {
                    invalid(format!(
                        "`{item}`: rotation must be 90, 180 or 270, like 3r90"
                    ))
                })?;
                if angle.rem_euclid(90) != 0 {
                    return Err(invalid(format!(
                        "`{item}`: rotation must be a multiple of 90"
                    )));
                }
                (range, angle)
            }
            _ => (item, 0),
        };
        for page in parse_pages(range, total)? {
            picks.push(Pick {
                source: 0,
                page,
                rotate,
            });
        }
    }
    if picks.len() > 100_000 {
        return Err(invalid("the layout produces too many pages (limit 100000)"));
    }
    let (path, kept) = write_picks(args, &doc, &picks, "organized")?;
    Ok(Output::written(
        &[path],
        json!({ "pages": kept, "source_pages": total }),
    ))
}

pub fn duplicate(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let total = count(&doc);
    let pages = parse_pages(args.str("pages")?, total)?;
    let copies = args.uint("copies")?;
    let mut picks = Vec::new();
    if args.str("order")? == "collated" {
        for _ in 0..copies {
            picks.extend(pages.iter().map(|page| Pick::new(0, *page)));
        }
    } else {
        for page in &pages {
            picks.extend((0..copies).map(|_| Pick::new(0, *page)));
        }
    }
    if picks.len() > 100_000 {
        return Err(invalid("that would create more than 100000 pages"));
    }
    let (path, kept) = write_picks(args, &doc, &picks, "duplicated")?;
    Ok(Output::written(&[path], json!({ "pages": kept })))
}

pub fn reverse(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let picks: Vec<Pick> = (1..=count(&doc))
        .rev()
        .map(|page| Pick::new(0, page))
        .collect();
    let (path, kept) = write_picks(args, &doc, &picks, "reversed")?;
    Ok(Output::written(&[path], json!({ "pages": kept })))
}

pub fn interleave(args: &Args) -> Result<Output> {
    let first_path = args.path("input")?;
    let second_path = args.path("second")?;
    let first = load(args, &first_path)?;
    let second = load(args, &second_path)?;
    let (a, b) = (count(&first), count(&second));
    let mut second_order: Vec<u32> = (1..=b).collect();
    if args.bool("reverse_second") {
        second_order.reverse();
    }
    let mut picks = Vec::new();
    for index in 0..a.max(b) as usize {
        if index < a as usize {
            picks.push(Pick::new(0, index as u32 + 1));
        }
        if let Some(page) = second_order.get(index) {
            picks.push(Pick::new(1, *page));
        }
    }
    let mut out = assemble(&[first, second], &picks)?;
    let path = pdf_target(args, &first_path, "interleaved");
    save(&mut out, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages": picks.len(), "first_pages": a, "second_pages": b }),
    ))
}

pub fn rotate(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let angle: i64 = args
        .str("angle")?
        .parse()
        .map_err(|_| invalid("`angle` must be 90, 180, 270 or -90"))?;
    let ids = page_ids(&doc);
    let mask = selected(args, "pages", ids.len() as u32)?;
    let mut rotated = 0;
    for (id, chosen) in ids.iter().zip(&mask) {
        if !chosen {
            continue;
        }
        let current = rotation(&doc, *id);
        let next = (current + angle).rem_euclid(360);
        let dict: &mut Dictionary = doc
            .get_dictionary_mut(*id)
            .context("page object is not a dictionary")?;
        dict.set("Rotate", Object::Integer(next));
        rotated += 1;
    }
    let path = pdf_target(args, &input, "rotated");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages_rotated": rotated, "angle": angle }),
    ))
}
