#![allow(unsafe_code)]

use anyhow::{Context, Result};
use objc2_core_foundation::{CFData, CFMutableData};
use objc2_core_graphics::{
    CGContext, CGDataConsumer, CGDataProvider, CGPDFBox, CGPDFContextClose, CGPDFContextCreate,
    CGPDFDocument, CGPDFPage,
};

pub fn embed_fonts(bytes: &[u8]) -> Result<Vec<u8>> {
    let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(bytes)))
        .context("macOS could not read the PDF")?;
    let document =
        CGPDFDocument::with_provider(Some(&provider)).context("macOS could not open the PDF")?;
    let written = CFMutableData::new(None, 0).context("not enough memory to redraw the PDF")?;
    let consumer = CGDataConsumer::with_cf_data(Some(&written))
        .context("not enough memory to redraw the PDF")?;
    let context = unsafe { CGPDFContextCreate(Some(&consumer), std::ptr::null(), None) }
        .context("macOS could not start a new PDF")?;
    for number in 1..=CGPDFDocument::number_of_pages(Some(&document)) {
        let page = CGPDFDocument::page(Some(&document), number)
            .with_context(|| format!("macOS could not read page {number}"))?;
        let frame = CGPDFPage::box_rect(Some(&page), CGPDFBox::MediaBox);
        unsafe { CGContext::begin_page(Some(&context), &raw const frame) };
        CGContext::draw_pdf_page(Some(&context), Some(&page));
        CGContext::end_page(Some(&context));
    }
    CGPDFContextClose(Some(&context));
    Ok(written.to_vec())
}
