//! Read a page's characters and their places for text selection.
use super::normalized_bounds;
use crate::text_selection::{PageText, TextChar};
use anyhow::Result;
use pdfium_render::prelude::*;

pub(super) fn page_text(page: &PdfPage<'_>) -> Result<PageText> {
    let config = PdfRenderConfig::new().set_fixed_size(10_000, 10_000);
    let text = page.text()?;
    let mut chars = Vec::new();
    let mut high = None;
    for char in text.chars().iter() {
        let unit = char.unicode_value();
        // Windows builds of PDFium can split a character into a surrogate pair.
        if (0xD800..0xDC00).contains(&unit) {
            high = Some(unit);
            continue;
        }
        let value = match (high.take(), unit) {
            (Some(high), 0xDC00..0xE000) => {
                char::from_u32(0x10000 + ((high - 0xD800) << 10) + (unit - 0xDC00))
            }
            // PDFium's marker for a hyphen that splits a word at a line end.
            (_, 2) => Some('-'),
            (_, 0 | 0xFFFE | 0xFFFF) => None,
            _ => char::from_u32(unit),
        };
        let Some(value) = value else {
            continue;
        };
        let bounds = match char.loose_bounds() {
            Ok(rect) => normalized_bounds(page, rect, &config)?,
            Err(_) => None,
        };
        // Text outside the visible page must not be copied unnoticed.
        if bounds.is_some() || value.is_whitespace() {
            chars.push(TextChar { value, bounds });
        }
    }
    Ok(PageText::new(chars))
}
