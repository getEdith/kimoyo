use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_syntax::object::Dict;
use hayro::hayro_interpret::hayro_syntax::page::Page;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask,
    interpret_page,
};
use hayro::kurbo::{BezPath, Rect};

pub struct Shared<'d, 'a>(pub &'d mut dyn Device<'a>);

pub fn interpret<'a>(page: &Page<'a>, context: &mut Context<'a>, device: &mut dyn Device<'a>) {
    interpret_page(page, context, &mut Shared(device));
}

impl<'a> Device<'a> for Shared<'_, 'a> {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        self.0.draw_path(path, props, mode);
    }
    fn push_clip_path(&mut self, path: &ClipPath) {
        self.0.push_clip_path(path);
    }
    fn push_clip_rect(&mut self, rect: &Rect) {
        self.0.push_clip_rect(rect);
    }
    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'a>>,
        blend: BlendMode,
    ) {
        self.0.push_transparency_group(opacity, mask, blend);
    }
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        self.0.draw_glyph_run(run, props, mode);
    }
    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.0.draw_image(image, props);
    }
    fn pop_clip(&mut self) {
        self.0.pop_clip();
    }
    fn pop_transparency_group(&mut self) {
        self.0.pop_transparency_group();
    }
    fn draw_rect(&mut self, rect: &Rect, props: DrawProps<'a>, mode: &DrawMode) {
        self.0.draw_rect(rect, props, mode);
    }
    fn begin_marked_content(&mut self, tag: &[u8], properties: Option<&Dict<'_>>) {
        self.0.begin_marked_content(tag, properties);
    }
    fn end_marked_content(&mut self) {
        self.0.end_marked_content();
    }
}
