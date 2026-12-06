use std::io::{self, BufWriter, Write as _};
use std::path::Path;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::{cursor, queue, terminal};
use hayro::hayro_syntax::page::Page;
use image::RgbaImage;
use image::imageops::FilterType;
use serde_json::json;

use super::graphics::{self, PROTOCOLS, Placement, Protocol, Screen};
use super::{RawMode, invalid, require_terminal, unsupported};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, int, short};
use crate::tools::design::render::{self as picture, Photo, Picture};
use crate::tools::pdf::render::{Renderer, open_pdf};
use crate::tools::pdf::{PAGES_HELP, parse_pages};
use crate::{aliases, examples, params};

const MAX_VIEWER_PAGES: usize = 200;
const BLOCK_OVERSAMPLE: f64 = 3.0;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "image-view",
            Category::Image,
            "Show an image in the terminal using kitty, iTerm2 or sixel graphics, or colored half blocks anywhere else",
            params![
                file("input", "Image to show: PNG, JPEG, WebP, AVIF, GIF, BMP, TIFF, SVG and more").pos(),
                int("width", "Columns to fill; defaults to fitting the whole image in the window", 4, 1000).optional(),
                choice("protocol", "How to draw; auto picks the best one the terminal supports", PROTOCOLS).default("auto"),
            ],
            image_view,
        )
        .terminal()
        .aliases(aliases![
            alias("image-viewer", "View an image right in the terminal"),
        ])
        .examples(examples![
            example("Show a photo", r##"{"input":"{photo}"}"##),
            example("Half blocks, 60 columns wide", r##"{"input":"{alpha}","width":60,"protocol":"blocks"}"##),
        ]),
        Tool::new(
            "pdf-view",
            Category::Pdf,
            "Show PDF pages in the terminal at the full window width",
            params![
                file("input", "PDF file").pos(),
                short("pages", PAGES_HELP).len(1, 2000).default("1"),
                short("password", "Password, if the PDF is protected").len(1, 128).optional(),
                int("width", "Columns to fill; defaults to the window width", 4, 1000).optional(),
                choice("protocol", "How to draw; auto picks the best one the terminal supports", PROTOCOLS).default("auto"),
            ],
            pdf_view,
        )
        .terminal()
        .aliases(aliases![alias("pdf-viewer", "Read PDF pages in the terminal")])
        .examples(examples![
            example("First page", r##"{"input":"{pdf}"}"##),
            example("Pages 1 to 3 as half blocks", r##"{"input":"{pdf}","pages":"1-3","protocol":"blocks"}"##),
        ]),
        Tool::new(
            "pdf-present",
            Category::Pdf,
            "Present a PDF full screen in the terminal: arrows, space and page keys move, a number then Enter jumps, q quits",
            params![
                file("input", "PDF file").pos(),
                int("start", "Page to begin on", 1, 1_000_000).default("1"),
                short("password", "Password, if the PDF is protected").len(1, 128).optional(),
                choice("protocol", "How to draw; auto picks the best one the terminal supports", PROTOCOLS).default("auto"),
            ],
            pdf_present,
        )
        .terminal()
        .aliases(aliases![
            alias("pdf-presentation", "Run a PDF as a full-screen slideshow in the terminal"),
            alias("pdf-slideshow", "Step through PDF pages full screen"),
        ])
        .examples(examples![
            example("Present from the first page", r##"{"input":"{pdf}"}"##),
            example("Start on page 2", r##"{"input":"{pdf}","start":2}"##),
        ]),
    ]
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn columns(args: &Args, screen: Screen) -> u16 {
    args.opt_int("width")
        .map_or(screen.cols, |width| (width as u16).min(screen.cols))
        .max(1)
}

fn finish_line(out: &mut impl io::Write, protocol: Protocol) -> io::Result<()> {
    if protocol == Protocol::Blocks {
        Ok(())
    } else {
        out.write_all(b"\n")
    }
}

fn image_view(args: &Args) -> Result<Output> {
    require_terminal("image-view", false)?;
    let path = args.path("input")?;
    let protocol = Protocol::pick(args.str("protocol")?);
    let screen = Screen::current();
    let photo = Photo::open(&path)?;
    let vector = matches!(photo.picture, Picture::Vector(..));
    let size = (f64::from(photo.width), f64::from(photo.height));
    let placement = if args.has("width") {
        graphics::fit(
            size,
            protocol,
            screen.cell,
            columns(args, screen),
            None,
            true,
        )
    } else {
        let rows = screen.rows.saturating_sub(2).max(1);
        graphics::fit(size, protocol, screen.cell, screen.cols, Some(rows), vector)
    };
    let image = match &photo.picture {
        Picture::Vector(text, _) => picture::render(text, placement.width, placement.height)?,
        Picture::Raster(raster) => raster.to_rgba8(),
    };
    let mut out = BufWriter::new(io::stdout().lock());
    graphics::draw(&mut out, &image, protocol, placement, None)?;
    finish_line(&mut out, protocol)?;
    out.flush()?;
    Ok(Output::with(
        format!(
            "{}  {}x{}  {} columns  {}",
            file_name(&path),
            photo.width,
            photo.height,
            placement.cols,
            protocol.name()
        ),
        json!({
            "width": photo.width,
            "height": photo.height,
            "columns": placement.cols,
            "rows": placement.rows,
            "protocol": protocol.name(),
        }),
    ))
}

fn render_page<'a>(
    renderer: &Renderer<'a>,
    page: &'a Page<'a>,
    placement: Placement,
    protocol: Protocol,
) -> Result<RgbaImage> {
    let (page_width, _) = page.render_dimensions();
    let factor = if protocol == Protocol::Blocks {
        BLOCK_OVERSAMPLE
    } else {
        1.0
    };
    let scale = f64::from(placement.width) * factor / f64::from(page_width).max(1.0);
    Renderer::check(page, scale)?;
    let image = renderer.page(page, scale)?;
    if protocol == Protocol::Blocks {
        Ok(image::imageops::resize(
            &image,
            placement.width,
            placement.height,
            FilterType::Triangle,
        ))
    } else {
        Ok(image)
    }
}

fn page_size(page: &Page<'_>) -> (f64, f64) {
    let (width, height) = page.render_dimensions();
    (f64::from(width), f64::from(height))
}

fn pdf_view(args: &Args) -> Result<Output> {
    require_terminal("pdf-view", false)?;
    let path = args.path("input")?;
    let pdf = open_pdf(&path, args.opt_str("password"))?;
    let pages = pdf.pages();
    let total = pages.len() as u32;
    let selection = parse_pages(args.str("pages")?, total)?;
    if selection.len() > MAX_VIEWER_PAGES {
        return Err(invalid(format!(
            "that is {} pages; show at most {MAX_VIEWER_PAGES} at a time",
            selection.len()
        )));
    }
    let protocol = Protocol::pick(args.str("protocol")?);
    let screen = Screen::current();
    let cols = columns(args, screen);
    let renderer = Renderer::new();
    let mut out = BufWriter::new(io::stdout().lock());
    for number in &selection {
        let Some(page) = pages.get(*number as usize - 1) else {
            continue;
        };
        let placement = graphics::fit(page_size(page), protocol, screen.cell, cols, None, true);
        let image = render_page(&renderer, page, placement, protocol)?;
        graphics::draw(&mut out, &image, protocol, placement, None)?;
        finish_line(&mut out, protocol)?;
        writeln!(out, "\x1b[2mpage {number} of {total}\x1b[0m")?;
        out.flush()?;
    }
    Ok(Output::with(
        format!(
            "{}  {} of {total} pages  {}",
            file_name(&path),
            selection.len(),
            protocol.name()
        ),
        json!({ "pages": selection, "total": total, "protocol": protocol.name() }),
    ))
}

enum Step {
    Stay,
    Go(usize),
    Quit,
}

fn key_step(key: KeyEvent, current: usize, total: usize, typed: &mut String) -> Step {
    if key.kind == KeyEventKind::Release {
        return Step::Stay;
    }
    let last = total.saturating_sub(1);
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let step = match key.code {
        KeyCode::Char('c' | 'd') if control => Step::Quit,
        KeyCode::Char('q') | KeyCode::Esc => Step::Quit,
        KeyCode::Char(digit) if digit.is_ascii_digit() => {
            if typed.len() < 9 {
                typed.push(digit);
            }
            return Step::Stay;
        }
        KeyCode::Enter | KeyCode::Char('g') if !typed.is_empty() => {
            let wanted = typed.parse::<usize>().unwrap_or(1).clamp(1, total.max(1));
            Step::Go(wanted - 1)
        }
        KeyCode::Right
        | KeyCode::Down
        | KeyCode::PageDown
        | KeyCode::Enter
        | KeyCode::Char(' ' | 'l' | 'j' | 'n') => Step::Go((current + 1).min(last)),
        KeyCode::Left
        | KeyCode::Up
        | KeyCode::PageUp
        | KeyCode::Backspace
        | KeyCode::Char('h' | 'k' | 'p') => Step::Go(current.saturating_sub(1)),
        KeyCode::Home | KeyCode::Char('g') => Step::Go(0),
        KeyCode::End | KeyCode::Char('G') => Step::Go(last),
        _ => Step::Stay,
    };
    typed.clear();
    step
}

fn present_page<'a>(
    out: &mut impl io::Write,
    renderer: &Renderer<'a>,
    page: &'a Page<'a>,
    protocol: Protocol,
    status: &str,
) -> Result<()> {
    let screen = Screen::current();
    let area = screen.rows.saturating_sub(1).max(1);
    let placement = graphics::fit(
        page_size(page),
        protocol,
        screen.cell,
        screen.cols,
        Some(area),
        true,
    );
    let image = render_page(renderer, page, placement, protocol)?;
    if protocol == Protocol::Kitty {
        graphics::kitty_clear(out)?;
    }
    queue!(out, terminal::Clear(terminal::ClearType::All))?;
    let x = screen.cols.saturating_sub(placement.cols) / 2;
    let y = area.saturating_sub(placement.rows) / 2;
    graphics::draw(out, &image, protocol, placement, Some((x, y)))?;
    let visible: String = status.chars().take(screen.cols as usize).collect();
    queue!(out, cursor::MoveTo(0, screen.rows.saturating_sub(1)))?;
    write!(out, "\x1b[2m{visible}\x1b[0m")?;
    out.flush()?;
    Ok(())
}

fn pdf_present(args: &Args) -> Result<Output> {
    require_terminal("pdf-present", true)?;
    let path = args.path("input")?;
    let pdf = open_pdf(&path, args.opt_str("password"))?;
    let pages = pdf.pages();
    let total = pages.len();
    if total == 0 {
        return Err(unsupported(format!("{} has no pages", path.display())));
    }
    let start = args.uint("start")? as usize;
    if start > total {
        return Err(invalid(format!(
            "`start` is page {start} but the document has {total} pages"
        )));
    }
    let protocol = Protocol::pick(args.str("protocol")?);
    let renderer = Renderer::new();
    let name = file_name(&path);
    let mut current = start - 1;
    let mut seen = 1usize;
    let mut typed = String::new();
    {
        let _raw = RawMode::enter(true)?;
        let mut out = BufWriter::new(io::stdout().lock());
        let mut redraw = true;
        loop {
            if redraw {
                let page = pages
                    .get(current)
                    .ok_or_else(|| invalid("page out of range"))?;
                let jump = if typed.is_empty() {
                    String::new()
                } else {
                    format!("  go to {typed}")
                };
                let status = format!(
                    " {} / {total}  {name}{jump}   arrows, space: move   number + Enter: jump   q: quit",
                    current + 1
                );
                present_page(&mut out, &renderer, page, protocol, &status)?;
                redraw = false;
            }
            match event::read()? {
                Event::Key(key) => {
                    let before = typed.len();
                    match key_step(key, current, total, &mut typed) {
                        Step::Quit => break,
                        Step::Go(next) => {
                            if next != current {
                                current = next;
                                seen += 1;
                            }
                            redraw = true;
                        }
                        Step::Stay => redraw = typed.len() != before,
                    }
                }
                Event::Resize(..) => redraw = true,
                _ => {}
            }
        }
    }
    Ok(Output::with(
        format!(
            "Presented {name}: {total} pages, stopped on page {}",
            current + 1
        ),
        json!({ "pages": total, "last_page": current + 1, "page_turns": seen, "protocol": protocol.name() }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn keys_move_through_slides() {
        let mut typed = String::new();
        assert!(matches!(
            key_step(press(KeyCode::Right), 0, 5, &mut typed),
            Step::Go(1)
        ));
        assert!(matches!(
            key_step(press(KeyCode::Char(' ')), 4, 5, &mut typed),
            Step::Go(4)
        ));
        assert!(matches!(
            key_step(press(KeyCode::Left), 0, 5, &mut typed),
            Step::Go(0)
        ));
        assert!(matches!(
            key_step(press(KeyCode::End), 0, 5, &mut typed),
            Step::Go(4)
        ));
        assert!(matches!(
            key_step(press(KeyCode::Char('3')), 0, 5, &mut typed),
            Step::Stay
        ));
        assert!(matches!(
            key_step(press(KeyCode::Enter), 0, 5, &mut typed),
            Step::Go(2)
        ));
        assert_eq!(typed, "");
        assert!(matches!(
            key_step(press(KeyCode::Char('9')), 0, 5, &mut typed),
            Step::Stay
        ));
        assert!(matches!(
            key_step(press(KeyCode::Char('g')), 0, 5, &mut typed),
            Step::Go(4)
        ));
        assert!(matches!(
            key_step(press(KeyCode::Char('q')), 0, 5, &mut typed),
            Step::Quit
        ));
        let control_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(matches!(key_step(control_c, 0, 5, &mut typed), Step::Quit));
    }

    #[test]
    fn viewers_refuse_without_a_terminal() {
        if io::IsTerminal::is_terminal(&io::stdout()) {
            return;
        }
        let error = require_terminal("image-view", false).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
    }
}
