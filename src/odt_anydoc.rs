use crate::conversion::warn;
use crate::package::images::{SaveImage, export_png_bytes};
use crate::{ConversionError, ConversionReport, FileFormat, MarkdownDocument, Ocr, Source};
use anydoc::model::{AssetId, Block, CellSlot, Document, ImageSource, Inline};
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Write};

const MAX_INPUT: u64 = 128 << 20;
const MAX_MARKDOWN: usize = 64 << 20;

/// Convert an ODT using AnyDoc for both text and structure.
///
/// Without an image callback, embedded images are omitted with a warning.
/// The existing ODT APIs continue to use native x2md.
pub fn convert_odt_with_anydoc<'a>(
    source: impl Into<Source<'a>>,
    ocr: Ocr<'a>,
) -> Result<MarkdownDocument, ConversionError> {
    convert_anydoc(source.into(), ocr, None)
}

/// Convert ODT with AnyDoc and save embedded PNGs through the same callback
/// contract as [`crate::convert_odt_to_with_images`].
pub fn convert_odt_with_anydoc_to_with_images<'a>(
    source: impl Into<Source<'a>>,
    ocr: Ocr<'a>,
    output: &mut (impl Write + ?Sized),
    mut save_image: impl FnMut(&str, &mut dyn Read) -> std::io::Result<String>,
) -> Result<ConversionReport, ConversionError> {
    let result = convert_anydoc(source.into(), ocr, Some(&mut save_image))?;
    output
        .write_all(result.markdown.as_bytes())
        .map_err(ConversionError::Write)?;
    Ok(result.report)
}

fn convert_anydoc(
    source: Source<'_>,
    ocr: Ocr<'_>,
    save_image: Option<&mut SaveImage<'_>>,
) -> Result<MarkdownDocument, ConversionError> {
    ocr.mode.reject_forced(FileFormat::Odt)?;
    let mut bytes = Vec::new();
    let mut read: Box<dyn Read + '_> = match source {
        Source::Path(path) => Box::new(std::fs::File::open(path).map_err(ConversionError::Read)?),
        Source::Bytes(bytes) => Box::new(Cursor::new(bytes)),
        Source::Reader(reader) => Box::new(reader),
    };
    read.by_ref()
        .take(MAX_INPUT + 1)
        .read_to_end(&mut bytes)
        .map_err(ConversionError::Read)?;
    if bytes.len() as u64 > MAX_INPUT {
        return Err(ConversionError::InvalidDocument(
            "ODT input exceeds 128 MiB.".into(),
        ));
    }
    if anydoc::Format::from_bytes(&bytes) != Some(anydoc::Format::Odt) {
        return Err(ConversionError::InvalidDocument(
            "The package media type is not ODT.".into(),
        ));
    }
    let doc = anydoc::to_document(&bytes, anydoc::Format::Odt).map_err(anydoc_error)?;
    let mut warnings = Vec::new();
    let mut paths = HashMap::new();
    let mut omitted = false;
    let mut total = 0usize;
    if let Some(save) = save_image {
        for id in image_ids(&doc) {
            let Some(asset) = doc.assets.get(id.0) else {
                omitted = true;
                continue;
            };
            if total.saturating_add(asset.bytes.len()) > 128 << 20 {
                omitted = true;
                continue;
            }
            if let Some(path) = export_png_bytes(&asset.bytes, paths.len() + 1, save)? {
                total += asset.bytes.len();
                paths.insert(id, path);
            } else {
                omitted = true;
            }
        }
    } else {
        omitted = !doc.assets.is_empty();
    }
    let mut markdown = anydoc::document_to_markdown_with_assets(&doc, &paths);
    if markdown.len() > MAX_MARKDOWN {
        return Err(ConversionError::InvalidDocument(
            "ODT Markdown exceeds 64 MiB.".into(),
        ));
    }
    filter_checklists(&mut markdown);
    if omitted {
        warn(
            &mut warnings,
            "odt_anydoc_assets_omitted",
            "Some embedded assets were not exported. Use the image callback for supported PNGs.",
        );
    }
    if Parser::new_ext(&markdown, Options::all())
        .any(|event| matches!(event, Event::Html(_) | Event::InlineHtml(_)))
    {
        warn(
            &mut warnings,
            "odt_anydoc_html",
            "AnyDoc produced embedded HTML in Markdown.",
        );
    }
    Ok(MarkdownDocument {
        markdown,
        report: ConversionReport {
            source_format: FileFormat::Odt,
            backends: vec!["anydoc"],
            warnings,
        },
    })
}

// Walk the same nested blocks the renderer uses, preserving first-use order.
fn image_ids(doc: &Document) -> Vec<AssetId> {
    fn inlines(items: &[Inline], ids: &mut Vec<AssetId>, seen: &mut HashSet<AssetId>) {
        for item in items {
            match item {
                Inline::Image {
                    source: ImageSource::Asset(id),
                    ..
                } if seen.insert(*id) => ids.push(*id),
                Inline::Link { content, .. } => inlines(content, ids, seen),
                _ => {}
            }
        }
    }
    fn blocks(items: &[Block], ids: &mut Vec<AssetId>, seen: &mut HashSet<AssetId>) {
        for item in items {
            match item {
                Block::Paragraph(content) | Block::Heading { content, .. } => {
                    inlines(content, ids, seen)
                }
                Block::List(list) => {
                    for item in &list.items {
                        blocks(&item.blocks, ids, seen);
                    }
                }
                Block::Table(table) => {
                    for slot in table.grid.iter().flatten() {
                        if let CellSlot::Origin(cell) = slot {
                            blocks(&cell.blocks, ids, seen);
                        }
                    }
                }
                Block::BlockQuote(inner) => blocks(inner, ids, seen),
                _ => {}
            }
        }
    }
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    blocks(&doc.blocks, &mut ids, &mut seen);
    for note in &doc.notes {
        blocks(&note.blocks, &mut ids, &mut seen);
    }
    ids
}

fn anydoc_error(error: anydoc::ConvertError) -> ConversionError {
    match error {
        anydoc::ConvertError::Io(error) => ConversionError::Read(error),
        error => ConversionError::InvalidDocument(format!("AnyDoc: {error}")),
    }
}

fn filter_checklists(markdown: &mut String) {
    let mut replacements = Vec::new();
    for (event, range) in Parser::new_ext(markdown, Options::all()).into_offset_iter() {
        if !matches!(event, Event::Start(Tag::Item)) {
            continue;
        }
        let line = markdown[range.start..].lines().next().unwrap_or("");
        let trimmed = line.trim_start_matches([' ', '\t']);
        let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
        let marker_len = if trimmed.starts_with(['-', '+', '*']) {
            1
        } else if (1..=9).contains(&digits)
            && matches!(trimmed.as_bytes().get(digits), Some(b'.' | b')'))
        {
            digits + 1
        } else {
            continue;
        };
        let after_marker = &trimmed[marker_len..];
        let content = after_marker.trim_start_matches([' ', '\t']);
        if content.len() == after_marker.len() {
            continue;
        }
        let Some(symbol) = content.chars().next() else {
            continue;
        };
        let replacement = match symbol {
            '☑' | '☒' => "[x]",
            '☐' => "[ ]",
            _ => continue,
        };
        if content[symbol.len_utf8()..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace())
        {
            continue;
        }
        let start = range.start + line.len() - content.len();
        replacements.push((start, symbol.len_utf8(), replacement));
    }
    for (start, len, replacement) in replacements.into_iter().rev() {
        markdown.replace_range(start..start + len, replacement);
    }
}

#[cfg(test)]
mod tests {
    use super::filter_checklists;

    #[test]
    fn converts_list_items_but_not_code_or_prose() {
        let mut text =
            "☑ prose\n\n- ☑ Done\n- ☐ Open\n  - ☒ Nested\n\n1. ☑ Ordered\n\n```\n- ☑ code\n```\n"
                .to_owned();
        filter_checklists(&mut text);
        assert_eq!(
            text,
            "☑ prose\n\n- [x] Done\n- [ ] Open\n  - [x] Nested\n\n1. [x] Ordered\n\n```\n- ☑ code\n```\n"
        );
    }
}
