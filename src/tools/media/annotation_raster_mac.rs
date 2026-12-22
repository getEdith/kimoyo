#![allow(unsafe_code)]

use std::ptr::{self, NonNull};

use anyhow::{Result, anyhow};
use objc2_core_foundation::{
    CFArray, CFAttributedString, CFBoolean, CFDictionary, CFIndex, CFMutableAttributedString,
    CFNumber, CFRange, CFRetained, CFString, CFType, CGFloat, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBlendMode, CGColor, CGColorSpace, CGContext, CGGradient,
    CGGradientDrawingOptions, CGImageAlphaInfo, CGLineJoin, CGPath, CGTextDrawingMode,
    kCGColorSpaceSRGB,
};
use objc2_core_text::{
    CTFont, CTFontDescriptor, CTFramesetter, CTLine, CTRun, CTTypesetter, kCTFontAttributeName,
    kCTFontFamilyNameAttribute, kCTFontNameAttribute, kCTFontStyleNameAttribute,
    kCTForegroundColorAttributeName, kCTForegroundColorFromContextAttributeName,
    kCTKernAttributeName, kCTLigatureAttributeName,
};

use super::annotation_raster::{
    Align, Anchor, Arrow, CaptionRasters, CaptionStyle, HIGHLIGHT, PlainText, Raster,
};
use super::common::invalid;

const PLAIN_FONT: &str = "HelveticaNeue-Bold";

struct Bitmap {
    context: CFRetained<CGContext>,
    buffer: Vec<u8>,
    width: usize,
    height: usize,
}

impl Bitmap {
    fn new(width: usize, height: usize, space: &CGColorSpace) -> Result<Self> {
        let mut buffer = vec![0u8; width * height * 4];
        let context = unsafe {
            CGBitmapContextCreate(
                buffer.as_mut_ptr().cast(),
                width,
                height,
                8,
                width * 4,
                Some(space),
                CGImageAlphaInfo::PremultipliedLast.0,
            )
        }
        .ok_or_else(|| anyhow!("Core Graphics could not make a {width}x{height} bitmap"))?;
        Ok(Self {
            context,
            buffer,
            width,
            height,
        })
    }

    fn srgb(width: usize, height: usize) -> Result<Self> {
        let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }
            .ok_or_else(|| anyhow!("Core Graphics has no sRGB colour space"))?;
        Self::new(width, height, &space)
    }

    fn device(width: usize, height: usize) -> Result<Self> {
        let space = CGColorSpace::new_device_rgb()
            .ok_or_else(|| anyhow!("Core Graphics has no device RGB colour space"))?;
        Self::new(width, height, &space)
    }

    fn snapshot(&self) -> Raster {
        CGContext::flush(Some(&self.context));
        Raster {
            width: self.width,
            height: self.height,
            rgba: self.buffer.clone(),
        }
    }

    fn finish(self) -> Raster {
        CGContext::flush(Some(&self.context));
        let Self {
            context,
            buffer,
            width,
            height,
        } = self;
        drop(context);
        Raster {
            width,
            height,
            rgba: buffer,
        }
    }
}

fn cf_type<T: AsRef<CFType> + ?Sized>(value: &T) -> &CFType {
    value.as_ref()
}

fn srgb_color(rgba: [f64; 4]) -> Result<CFRetained<CGColor>> {
    let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }
        .ok_or_else(|| anyhow!("Core Graphics has no sRGB colour space"))?;
    let components: [CGFloat; 4] = rgba;
    unsafe { CGColor::new(Some(&space), components.as_ptr()) }
        .ok_or_else(|| anyhow!("Core Graphics could not make a colour"))
}

fn generic([red, green, blue]: [f64; 3]) -> CFRetained<CGColor> {
    CGColor::new_generic_rgb(red, green, blue, 1.0)
}

pub fn plain_text(job: &PlainText) -> Result<Raster> {
    let (width, height) = job.size;
    let font =
        unsafe { CTFont::with_name(&CFString::from_str(PLAIN_FONT), job.font_size, ptr::null()) };
    let color = generic(job.color);
    let keys: [&CFString; 2] = unsafe { [kCTFontAttributeName, kCTForegroundColorAttributeName] };
    let values: [&CFType; 2] = [cf_type(&*font), cf_type(&*color)];
    let attributes = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
    let string = CFString::from_str(&job.text);
    let attributed =
        unsafe { CFAttributedString::new(None, Some(&string), Some(attributes.as_opaque())) }
            .ok_or_else(|| anyhow!("Core Foundation could not make the caption string"))?;
    let text = CFMutableAttributedString::new_copy(None, 0, Some(&attributed))
        .ok_or_else(|| anyhow!("Core Foundation could not copy the caption string"))?;
    if let Some((offset, length)) = job.highlight {
        let marked = generic(HIGHLIGHT);
        unsafe {
            CFMutableAttributedString::set_attribute(
                Some(&text),
                CFRange::new(offset as CFIndex, length as CFIndex),
                Some(kCTForegroundColorAttributeName),
                Some(cf_type(&*marked)),
            );
        }
    }
    let bitmap = Bitmap::srgb(width, height)?;
    let context = &bitmap.context;
    if let Some([red, green, blue]) = job.plate {
        CGContext::set_rgb_fill_color(Some(context), red, green, blue, 1.0);
        CGContext::fill_rect(
            Some(context),
            CGRect::new(
                CGPoint::new(0.0, 0.0),
                CGSize::new(width as f64, height as f64),
            ),
        );
    }
    unsafe {
        let setter = CTFramesetter::with_attributed_string(&text);
        let path = CGPath::with_rect(
            CGRect::new(
                CGPoint::new(6.0, 2.0),
                CGSize::new(width as f64 - 12.0, height as f64 - 4.0),
            ),
            ptr::null(),
        );
        let frame = setter.frame(CFRange::new(0, 0), &path, None);
        frame.draw(context);
    }
    Ok(bitmap.finish())
}

pub fn arrow(job: &Arrow) -> Result<Raster> {
    let (width, height) = job.canvas;
    let [x, y, w, h] = job.region;
    let bitmap = Bitmap::device(width, height)?;
    let context = Some(&*bitmap.context);
    let color = generic(job.color);
    CGContext::set_stroke_color_with_color(context, Some(&color));
    CGContext::set_line_width(context, job.line_width);
    let (right, middle) = (x + w, y + h / 2.0);
    CGContext::move_to_point(context, x, middle);
    CGContext::add_line_to_point(context, right, middle);
    CGContext::move_to_point(context, right - w * 0.22, middle + h * 0.3);
    CGContext::add_line_to_point(context, right, middle);
    CGContext::add_line_to_point(context, right - w * 0.22, middle - h * 0.3);
    CGContext::stroke_path(context);
    Ok(bitmap.finish())
}

fn normalized(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect()
}

fn caption_font(style: &CaptionStyle) -> Result<CFRetained<CTFont>> {
    let missing = || {
        invalid(format!(
            "the font {} {} is not installed",
            style.font_family, style.font_style
        ))
    };
    let keys: [&CFString; 1] = unsafe { [kCTFontFamilyNameAttribute] };
    let family = CFString::from_str(&style.font_family);
    let values: [&CFType; 1] = [cf_type(&*family)];
    let attributes = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
    let descriptor = unsafe { CTFontDescriptor::with_attributes(attributes.as_opaque()) };
    let members = unsafe { descriptor.matching_font_descriptors(None) }.ok_or_else(missing)?;
    let members: &CFArray<CTFontDescriptor> = unsafe { members.cast_unchecked() };
    let wanted = normalized(&style.font_style);
    let name = members
        .iter()
        .find_map(|member| {
            let family_name = unsafe { member.attribute(kCTFontFamilyNameAttribute) }?
                .downcast::<CFString>()
                .ok()?;
            if family_name.to_string() != style.font_family {
                return None;
            }
            let style_name = unsafe { member.attribute(kCTFontStyleNameAttribute) }?
                .downcast::<CFString>()
                .ok()?;
            if normalized(&style_name.to_string()) != wanted {
                return None;
            }
            unsafe { member.attribute(kCTFontNameAttribute) }?
                .downcast::<CFString>()
                .ok()
        })
        .ok_or_else(missing)?;
    let font = unsafe { CTFont::with_name(&name, style.font_size, ptr::null()) };
    if unsafe { font.post_script_name() }.to_string() != name.to_string() {
        return Err(missing());
    }
    Ok(font)
}

fn ascent(font: &CTFont, style: &CaptionStyle) -> f64 {
    let value = unsafe { font.ascent() };
    if style.font_bounds {
        value.ceil()
    } else {
        value
    }
}

fn descent(font: &CTFont, style: &CaptionStyle) -> f64 {
    let value = unsafe { font.descent() };
    if style.font_bounds {
        value.ceil()
    } else {
        value
    }
}

struct Line {
    text: CFRetained<CTLine>,
    baseline: CGPoint,
    glyphs: Vec<u16>,
    positions: Vec<CGPoint>,
}

struct Layout {
    font: CFRetained<CTFont>,
    lines: Vec<Line>,
}

fn run_font_matches(run: &CTRun, font: &CTFont) -> bool {
    let attributes = unsafe { run.attributes() };
    let attributes: &CFDictionary<CFString, CFType> = unsafe { attributes.cast_unchecked() };
    let Some(value) = attributes.get(unsafe { kCTFontAttributeName }) else {
        return false;
    };
    let Ok(run_font) = value.downcast::<CTFont>() else {
        return false;
    };
    unsafe { run_font.post_script_name().to_string() == font.post_script_name().to_string() }
}

fn run_glyphs(run: &CTRun) -> Vec<u16> {
    let count = unsafe { run.glyph_count() }.max(0) as usize;
    let mut glyphs = vec![0u16; count];
    if let Some(buffer) = NonNull::new(glyphs.as_mut_ptr()) {
        if count > 0 {
            unsafe { run.glyphs(CFRange::new(0, 0), buffer) };
        }
    }
    glyphs
}

fn layout(text: &str, style: &CaptionStyle) -> Result<Layout> {
    let font = caption_font(style)?;
    let mut keys: Vec<&CFString> = unsafe {
        vec![
            kCTFontAttributeName,
            kCTForegroundColorFromContextAttributeName,
        ]
    };
    let yes = CFBoolean::new(true);
    let zero = CFNumber::new_i64(0);
    let mut values: Vec<&CFType> = vec![cf_type(&*font), cf_type(yes)];
    if style.font_bounds {
        keys.extend(unsafe { [kCTKernAttributeName, kCTLigatureAttributeName] });
        values.extend([cf_type(&*zero), cf_type(&*zero)]);
    }
    let attributes = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let string = CFString::from_str(paragraph);
        let attributed =
            unsafe { CFAttributedString::new(None, Some(&string), Some(attributes.as_opaque())) }
                .ok_or_else(|| anyhow!("Core Foundation could not make the caption string"))?;
        let length = paragraph.encode_utf16().count() as CFIndex;
        let typesetter = unsafe { CTTypesetter::with_attributed_string(&attributed) };
        if length == 0 {
            lines.push(unsafe { CTLine::with_attributed_string(&attributed) });
        }
        let mut offset: CFIndex = 0;
        while offset < length {
            let taken = unsafe { typesetter.suggest_line_break(offset, style.width) };
            if taken <= 0 {
                return Err(invalid("the caption width cannot fit a glyph"));
            }
            lines.push(unsafe { typesetter.line(CFRange::new(offset, taken)) });
            offset += taken;
        }
    }
    let rise = ascent(&font, style);
    let height =
        rise + descent(&font, style) + lines.len().saturating_sub(1) as f64 * style.line_advance;
    let left = style.x
        - match style.alignment {
            Align::Center => style.width / 2.0,
            Align::Right => style.width,
            Align::Left => 0.0,
        };
    let top = style.y
        - match style.anchor {
            Anchor::Center => height / 2.0,
            Anchor::Bottom => height,
            Anchor::Top => 0.0,
        };
    if !(left >= 0.0
        && left + style.width <= style.canvas.0
        && top >= 0.0
        && top + height <= style.canvas.1)
    {
        return Err(invalid(
            "the caption does not fit its reference canvas; adjust its position, width, size or line advance",
        ));
    }
    let mut placed = Vec::with_capacity(lines.len());
    for (index, line) in lines.into_iter().enumerate() {
        let mut glyphs = Vec::new();
        let mut positions = Vec::new();
        let mut advance_sum = 0.0;
        let mut ink: Option<CGRect> = None;
        let runs = unsafe { line.glyph_runs() };
        let runs: &CFArray<CTRun> = unsafe { runs.cast_unchecked() };
        for run in runs.iter() {
            let run_glyphs = run_glyphs(&run);
            if !run_font_matches(&run, &font) || run_glyphs.contains(&0) {
                return Err(invalid(format!(
                    "the caption has characters {} {} cannot draw",
                    style.font_family, style.font_style
                )));
            }
            if style.font_bounds && !run_glyphs.is_empty() {
                let count = run_glyphs.len();
                let mut advances = vec![CGSize::new(0.0, 0.0); count];
                let mut boxes =
                    vec![CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0)); count];
                let glyph_pointer = NonNull::new(run_glyphs.as_ptr().cast_mut())
                    .ok_or_else(|| anyhow!("no glyphs"))?;
                unsafe {
                    font.advances_for_glyphs(
                        objc2_core_text::CTFontOrientation::Horizontal,
                        glyph_pointer,
                        advances.as_mut_ptr(),
                        count as CFIndex,
                    );
                    font.bounding_rects_for_glyphs(
                        objc2_core_text::CTFontOrientation::Horizontal,
                        glyph_pointer,
                        boxes.as_mut_ptr(),
                        count as CFIndex,
                    );
                }
                for (glyph_box, advance) in boxes.iter().zip(&advances) {
                    positions.push(CGPoint::new(advance_sum, 0.0));
                    if glyph_box.size.width > 0.0 && glyph_box.size.height > 0.0 {
                        let shifted = CGRect::new(
                            CGPoint::new(glyph_box.origin.x + advance_sum, glyph_box.origin.y),
                            glyph_box.size,
                        );
                        ink = Some(ink.map_or(shifted, |seen| union(seen, shifted)));
                    }
                    advance_sum += advance.width.round();
                }
                glyphs.extend(run_glyphs);
            }
        }
        let width = if style.font_bounds {
            let (ink_left, ink_right) = ink.map_or((0.0, 0.0), |rect| {
                (rect.origin.x, rect.origin.x + rect.size.width)
            });
            advance_sum.max(ink_right).ceil() - ink_left.min(0.0).floor()
        } else {
            unsafe {
                line.typographic_bounds(ptr::null_mut(), ptr::null_mut(), ptr::null_mut())
                    - line.trailing_whitespace_width()
            }
        };
        if width > style.width + 0.01 {
            return Err(invalid("the caption width cannot fit a glyph"));
        }
        let x = left
            + match style.alignment {
                Align::Center => (style.width - width) / 2.0,
                Align::Right => style.width - width,
                Align::Left => 0.0,
            };
        placed.push(Line {
            text: line,
            baseline: CGPoint::new(
                x,
                style.canvas.1 - top - rise - index as f64 * style.line_advance,
            ),
            glyphs,
            positions,
        });
    }
    Ok(Layout {
        font,
        lines: placed,
    })
}

fn union(a: CGRect, b: CGRect) -> CGRect {
    let left = a.origin.x.min(b.origin.x);
    let bottom = a.origin.y.min(b.origin.y);
    let right = (a.origin.x + a.size.width).max(b.origin.x + b.size.width);
    let top = (a.origin.y + a.size.height).max(b.origin.y + b.size.height);
    CGRect::new(
        CGPoint::new(left, bottom),
        CGSize::new(right - left, top - bottom),
    )
}

pub fn check_caption(text: &str, style: &CaptionStyle) -> Result<()> {
    layout(text, style).map(drop)
}

fn draw_lines(layout: &Layout, context: &CGContext, stroke: f64, color: &CGColor, bounds: bool) {
    let context = Some(context);
    CGContext::set_text_drawing_mode(
        context,
        if stroke > 0.0 {
            CGTextDrawingMode::Stroke
        } else {
            CGTextDrawingMode::Fill
        },
    );
    CGContext::set_line_width(context, stroke * 2.0);
    CGContext::set_line_join(context, CGLineJoin::Round);
    CGContext::set_stroke_color_with_color(context, Some(color));
    CGContext::set_fill_color_with_color(context, Some(color));
    let Some(context) = context else {
        return;
    };
    for line in &layout.lines {
        if bounds {
            let positions: Vec<CGPoint> = line
                .positions
                .iter()
                .map(|point| CGPoint::new(point.x + line.baseline.x, point.y + line.baseline.y))
                .collect();
            if let (Some(glyphs), Some(points)) = (
                NonNull::new(line.glyphs.as_ptr().cast_mut()),
                NonNull::new(positions.as_ptr().cast_mut()),
            ) && !line.glyphs.is_empty()
            {
                unsafe {
                    layout
                        .font
                        .draw_glyphs(glyphs, points, line.glyphs.len(), context);
                }
            }
        } else {
            CGContext::set_text_position(Some(context), line.baseline.x, line.baseline.y);
            unsafe { line.text.draw(context) };
        }
    }
}

pub fn caption(text: &str, style: &CaptionStyle, size: (usize, usize)) -> Result<CaptionRasters> {
    let layout = layout(text, style)?;
    let (width, height) = size;
    let bitmap = Bitmap::srgb(width, height)?;
    let context = &*bitmap.context;
    CGContext::scale_ctm(
        Some(context),
        width as f64 / style.canvas.0,
        height as f64 / style.canvas.1,
    );
    if let Some(gradient) = &style.gradient {
        let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) };
        let colors = gradient
            .stops
            .iter()
            .map(|(_, color)| srgb_color(*color))
            .collect::<Result<Vec<_>>>()?;
        let colors = CFArray::<CGColor>::from_retained_objects(&colors);
        let locations: Vec<CGFloat> = gradient.stops.iter().map(|(at, _)| *at).collect();
        if let Some(ramp) = unsafe {
            CGGradient::with_colors(
                space.as_deref(),
                Some(colors.as_opaque()),
                locations.as_ptr(),
            )
        } {
            CGContext::draw_linear_gradient(
                Some(context),
                Some(&ramp),
                CGPoint::new(0.0, style.canvas.1 - gradient.start_y),
                CGPoint::new(0.0, style.canvas.1 - gradient.end_y),
                CGGradientDrawingOptions::DrawsBeforeStartLocation
                    | CGGradientDrawingOptions::DrawsAfterEndLocation,
            );
        }
    }
    let reference = CGRect::new(
        CGPoint::new(0.0, 0.0),
        CGSize::new(style.canvas.0, style.canvas.1),
    );
    let gradient_raster = bitmap.snapshot();
    CGContext::clear_rect(Some(context), reference);
    let mut shadow_raster = None;
    if let Some(shadow) = &style.shadow {
        CGContext::save_g_state(Some(context));
        CGContext::set_blend_mode(Some(context), CGBlendMode::Copy);
        if shadow.stroke_width > 0.0 {
            let color = srgb_color(shadow.stroke_color.unwrap_or(shadow.color))?;
            draw_lines(
                &layout,
                context,
                shadow.stroke_width,
                &color,
                style.font_bounds,
            );
        }
        let color = srgb_color(shadow.color)?;
        draw_lines(&layout, context, 0.0, &color, style.font_bounds);
        CGContext::restore_g_state(Some(context));
        shadow_raster = Some(bitmap.snapshot());
        CGContext::clear_rect(Some(context), reference);
    }
    if let Some(outline) = &style.outline
        && outline.width > 0.0
    {
        let color = srgb_color(outline.color)?;
        draw_lines(&layout, context, outline.width, &color, style.font_bounds);
    }
    let fill = srgb_color(style.fill)?;
    draw_lines(&layout, context, 0.0, &fill, style.font_bounds);
    Ok(CaptionRasters {
        gradient: gradient_raster,
        shadow: shadow_raster,
        text: bitmap.finish(),
    })
}
