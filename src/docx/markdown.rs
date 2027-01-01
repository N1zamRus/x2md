use super::{PACKAGE_R, images::ExportImage, invalid};
use crate::conversion::warn;
use crate::markdown::{escape_paragraph_start, push_destination, push_inline_math, push_text};
use crate::{ConversionError, ConversionWarning, MarkdownChunk};
use roxmltree::{Document, Node};
use std::collections::{HashMap, HashSet};

mod footnotes;
mod styles;
use footnotes::Footnotes;
use styles::{RunStyle, Styles};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const M: &str = mt_omml::NAMESPACE;
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const MAX_MARKDOWN_BYTES: usize = 64 << 20;

struct References<'a, 'i> {
    links: HashMap<&'a str, &'a str>,
    anchors: HashMap<&'a str, String>,
    footnotes: Footnotes<'a, 'i>,
}

#[derive(Clone, Copy)]
enum MathLayout {
    Paragraph,
    Inline,
    Cell,
}

fn restarts_after(definition: Option<Node<'_, '_>>, parent_level: usize, level: usize) -> bool {
    let restart = definition.and_then(|node| value(node, "lvlRestart"));
    match restart.and_then(|value| value.parse::<usize>().ok()) {
        Some(0) => false,
        Some(value) if value <= level => parent_level < value,
        _ => parent_level < level,
    }
}

pub(super) fn render(
    document: &Document<'_>,
    styles: Option<&Document<'_>>,
    numbering: Option<&Document<'_>>,
    rels: Option<&Document<'_>>,
    footnotes: Option<&Document<'_>>,
    footnote_rels: Option<&Document<'_>>,
    mut images: Option<&mut ExportImage<'_>>,
) -> Result<MarkdownChunk, ConversionError> {
    let root = document.root_element();
    let body = root
        .has_tag_name((W, "document"))
        .then(|| child(root, "body"))
        .flatten()
        .ok_or_else(|| invalid("Missing DOCX document body in word/document.xml."))?;
    let styles = Styles::new(styles);
    let numbers: HashMap<_, _> = elements(numbering, W, "num")
        .filter_map(|n| Some((n.attribute((W, "numId"))?, value(n, "abstractNumId")?)))
        .collect();
    let formats: HashMap<_, _> = elements(numbering, W, "abstractNum")
        .filter_map(|n| Some((n.attribute((W, "abstractNumId"))?, n)))
        .flat_map(|(id, n)| {
            n.children()
                .filter(|n| n.has_tag_name((W, "lvl")))
                .filter_map(move |level| Some(((id, level.attribute((W, "ilvl"))?), level)))
        })
        .collect();
    let overrides: HashMap<_, _> = elements(numbering, W, "num")
        .flat_map(|num| {
            num.attribute((W, "numId")).into_iter().flat_map(move |id| {
                num.children()
                    .filter(|child| child.has_tag_name((W, "lvlOverride")))
                    .filter_map(move |node| Some(((id, node.attribute((W, "ilvl"))?), node)))
            })
        })
        .collect();
    let mut references = References {
        links: hyperlinks(rels),
        anchors: internal_anchors(body, &styles),
        footnotes: Footnotes::new(footnotes)?,
    };

    let mut markdown = String::new();
    let mut warnings = Vec::new();
    let mut previous_list = false;
    let mut previous_checkbox = false;
    let mut list_widths: Vec<usize> = Vec::new();
    let mut list_sequences: Vec<Option<(&str, u64, char)>> = Vec::new();
    let mut counters: HashMap<(&str, usize), u64> = HashMap::new();
    let mut restarted_lists: HashMap<(&str, usize), (&str, u64)> = HashMap::new();
    let mut text = String::new();
    let mut nodes = visible_children(body, false).peekable();
    while let Some(node) = nodes.next() {
        if node.has_tag_name((W, "p")) {
            let style = styles.paragraph(child(node, "pPr"), &mut warnings);
            let mut list_info = None;
            let mut simplified_list = false;
            if style.heading.is_none()
                && let Some((id, level)) = style.numbering
            {
                let override_level = overrides.get(&(id, level)).copied();
                let definition = override_level
                    .and_then(|node| child(node, "lvl"))
                    .or_else(|| {
                        numbers
                            .get(id)
                            .and_then(|&id| formats.get(&(id, level)).copied())
                    });
                let parsed = level.parse::<usize>().ok().filter(|level| *level <= 8);
                if let (Some(level), Some(definition)) = (parsed, definition)
                    && matches!(
                        value(definition, "numFmt"),
                        Some(
                            "bullet"
                                | "decimal"
                                | "decimalZero"
                                | "lowerLetter"
                                | "upperLetter"
                                | "lowerRoman"
                                | "upperRoman"
                        )
                    )
                {
                    if value(definition, "lvlRestart")
                        .is_some_and(|restart| restart.parse::<usize>().is_err())
                    {
                        simplified_list = true;
                    }
                    let start_override =
                        override_level.and_then(|node| value(node, "startOverride"));
                    if start_override.is_some_and(|start| start.parse::<u64>().is_err()) {
                        simplified_list = true;
                    }
                    list_info = Some((id, level, definition, start_override));
                } else {
                    simplified_list = true;
                }
            }
            let mut list = list_info.is_some();
            let layout = if list || style.heading.is_some() {
                MathLayout::Inline
            } else {
                MathLayout::Paragraph
            };
            text.clear();
            inline(
                &mut text,
                node,
                &mut references,
                &mut warnings,
                layout,
                &mut images,
                style.run,
            )?;
            if text.trim().is_empty() {
                previous_checkbox = false;
                continue;
            }
            let mut marker = String::new();
            let mut separate_nested_list = false;
            // shortcut: Infer unlisted checkboxes only in adjacent paragraphs; native Word controls need separate handling.
            let bullet = list_info
                .is_some_and(|(_, _, definition, _)| value(definition, "numFmt") == Some("bullet"));
            let checkbox =
                (bullet || !list) && style.heading.is_none() && checkbox_marker(&text).is_some();
            let next_checkbox = checkbox
                && !bullet
                && !previous_checkbox
                && nodes.peek().is_some_and(|next| {
                    if !next.has_tag_name((W, "p")) {
                        return false;
                    }
                    let mut ignored = Vec::new();
                    let style = styles.paragraph(child(*next, "pPr"), &mut ignored);
                    if style.heading.is_some() || style.numbering.is_some() {
                        return false;
                    }
                    next.children()
                        .find(|n| n.has_tag_name((W, "r")))
                        .is_some_and(|run| {
                            let emphasis = style.run.emphasis(child(run, "rPr"), &mut ignored);
                            let starts_with_symbol = child(run, "t")
                                .and_then(|node| node.text())
                                .is_some_and(|text| text.starts_with(['☑', '☒', '☐']));
                            let text: String = next
                                .descendants()
                                .filter(|node| node.has_tag_name((W, "t")))
                                .filter(|node| {
                                    !node.ancestors().any(|parent| {
                                        parent.tag_name().namespace() == Some(W)
                                            && matches!(
                                                parent.tag_name().name(),
                                                "del" | "moveFrom" | "drawing" | "pict" | "object"
                                            )
                                    })
                                })
                                .filter_map(|node| node.text())
                                .collect();
                            !emphasis.bold
                                && !emphasis.italic
                                && starts_with_symbol
                                && checkbox_marker(&text).is_some()
                        })
                });
            let task = checkbox && (bullet || previous_checkbox || next_checkbox);
            let mut checked_task = false;
            if task {
                let (checked, remainder) = checkbox_marker(&text).expect("checkbox checked above");
                checked_task = checked;
                if !bullet {
                    marker.push_str(if checked { "- [x] " } else { "- [ ] " });
                }
                text = remainder.to_owned();
                list = true;
            }
            if let Some((id, level, definition, start_override)) = list_info {
                if !previous_list {
                    list_widths.clear();
                    list_sequences.clear();
                    restarted_lists.clear();
                }
                let actual_level = level.min(list_widths.len());
                list_sequences.truncate(actual_level + 1);
                if list_sequences.len() <= actual_level {
                    list_sequences.push(None);
                }
                if actual_level != level {
                    simplified_list = true;
                }
                counters.retain(|(candidate, existing_level), _| {
                    if *existing_level <= level {
                        return true;
                    }
                    let key = existing_level.to_string();
                    let child_definition = overrides
                        .get(&(*candidate, key.as_str()))
                        .and_then(|node| child(*node, "lvl"))
                        .or_else(|| {
                            numbers
                                .get(candidate)
                                .and_then(|id| formats.get(&(*id, key.as_str())).copied())
                        });
                    !restarts_after(child_definition, level, *existing_level)
                });
                restarted_lists.retain(|(abstract_id, existing_level), _| {
                    if *existing_level <= level {
                        return true;
                    }
                    let key = existing_level.to_string();
                    !restarts_after(
                        formats.get(&(*abstract_id, key.as_str())).copied(),
                        level,
                        *existing_level,
                    )
                });
                let format = value(definition, "numFmt");
                if format != Some("bullet") {
                    let start = start_override
                        .or_else(|| value(definition, "start"))
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(1);
                    let abstract_id = numbers.get(id).copied().unwrap_or(id);
                    let bridge_key = (abstract_id, level);
                    let previous_restart = restarted_lists.get(&bridge_key).copied();
                    let counter = counters.entry((id, level)).or_insert(start);
                    if start_override.is_some() && previous_restart.map(|state| state.0) != Some(id)
                    {
                        *counter = start;
                    } else if start_override.is_none()
                        && let Some((previous_id, next)) = previous_restart
                        && previous_id != id
                    {
                        *counter = next;
                    }
                    let format = format.unwrap_or("decimal");
                    let current_number = *counter;
                    let delimiter = match list_sequences[actual_level] {
                        Some((previous_id, next, delimiter)) => {
                            let continues_restart = start_override.is_none()
                                && previous_restart == Some((previous_id, current_number));
                            if next != current_number || (previous_id != id && !continues_restart) {
                                if delimiter == '.' { ')' } else { '.' }
                            } else {
                                delimiter
                            }
                        }
                        None => '.',
                    };
                    separate_nested_list = actual_level > 0
                        && actual_level == list_widths.len()
                        && current_number != 1;
                    marker = format!(
                        "{}{delimiter} ",
                        if *counter > 999_999_999 { 1 } else { *counter }
                    );
                    *counter = counter.saturating_add(1);
                    list_sequences[actual_level] = Some((id, *counter, delimiter));
                    if start_override.is_some() || previous_restart.is_some() {
                        restarted_lists.insert(bridge_key, (id, *counter));
                    }
                    let default_pattern = format!("%{}.", level + 1);
                    let pattern = value(definition, "lvlText").unwrap_or(&default_pattern);
                    if format != "decimal"
                        || pattern != default_pattern
                        || !matches!(value(definition, "suff"), None | Some("tab" | "space"))
                        || current_number > 999_999_999
                    {
                        simplified_list = true;
                    }
                } else {
                    list_sequences[actual_level] = None;
                    marker.push_str("- ");
                }
                let indent: usize = list_widths.iter().take(actual_level).sum();
                list_widths.truncate(actual_level);
                list_widths.push(marker.len());
                marker.insert_str(0, &" ".repeat(indent));
            }
            if task && bullet {
                marker.push_str(if checked_task { "[x] " } else { "[ ] " });
            }
            if simplified_list {
                warn(
                    &mut warnings,
                    "docx_list_simplified",
                    "Some list formatting was not preserved.",
                );
            }
            if !markdown.is_empty() {
                markdown.push_str(if previous_list && list && !separate_nested_list {
                    "\n"
                } else {
                    "\n\n"
                });
            }
            if let Some(level) = style.heading {
                markdown.push_str(&"######"[..level]);
                markdown.push(' ');
            } else if list {
                markdown.push_str(&marker);
            } else {
                escape_paragraph_start(&mut text, 0);
            }
            markdown.push_str(text.trim_end_matches('\n'));
            previous_list = list;
            previous_checkbox = task && !bullet;
        } else if node.has_tag_name((W, "tbl")) {
            table(
                &mut markdown,
                node,
                &mut references,
                &mut warnings,
                &mut images,
                &styles,
            )?;
            previous_list = false;
            previous_checkbox = false;
        }
        check_size(&markdown)?;
    }
    footnotes::append(
        &mut markdown,
        std::mem::take(&mut references.footnotes.used),
        &styles,
        footnote_rels,
        &mut warnings,
    )?;
    if !markdown.is_empty() {
        markdown.push('\n');
        check_size(&markdown)?;
    }
    Ok(MarkdownChunk {
        markdown,
        warnings,
        ..Default::default()
    })
}

fn checkbox_marker(text: &str) -> Option<(bool, &str)> {
    let mut chars = text.chars();
    let checked = match chars.next()? {
        '☑' | '☒' => true,
        '☐' => false,
        _ => return None,
    };
    let rest = chars.as_str().strip_prefix(' ')?;
    (!rest.trim().is_empty()).then_some((checked, rest))
}

fn safe_anchor(anchor: &str) -> bool {
    !anchor.is_empty()
        && anchor.len() <= 128
        && anchor
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn internal_anchors<'a>(body: Node<'a, '_>, styles: &Styles<'_>) -> HashMap<&'a str, String> {
    let targets: HashSet<_> = body
        .descendants()
        .filter(|node| node.has_tag_name((W, "hyperlink")))
        .filter_map(|node| node.attribute((W, "anchor")))
        .filter(|name| safe_anchor(name))
        .collect();
    if targets.is_empty() {
        return HashMap::new();
    }
    let mut counts = HashMap::new();
    for bookmark in body
        .descendants()
        .filter(|node| node.has_tag_name((W, "bookmarkStart")))
    {
        if !bookmark
            .parent()
            .is_some_and(|node| node.has_tag_name((W, "p")))
            || bookmark.ancestors().any(|node| {
                node.tag_name().namespace() == Some(W)
                    && matches!(
                        node.tag_name().name(),
                        "del" | "moveFrom" | "drawing" | "object" | "pict"
                    )
            })
        {
            continue;
        }
        if let Some(name) = bookmark
            .attribute((W, "name"))
            .filter(|name| targets.contains(name))
        {
            *counts.entry(name).or_insert(0usize) += 1;
        }
    }
    let mut headings = HashMap::<String, usize>::new();
    let mut used_slugs = HashSet::new();
    let mut result = HashMap::new();
    let mut unknown_slug_seen = false;
    for paragraph in visible_children(body, false).filter(|node| node.has_tag_name((W, "p"))) {
        if paragraph.ancestors().any(|node| {
            node.has_tag_name((W, "tbl"))
                || node.tag_name().namespace() == Some(W)
                    && matches!(
                        node.tag_name().name(),
                        "del" | "moveFrom" | "drawing" | "object" | "pict"
                    )
        }) {
            continue;
        }
        let mut ignored = Vec::new();
        if styles
            .paragraph(child(paragraph, "pPr"), &mut ignored)
            .heading
            .is_none()
        {
            continue;
        }
        // shortcut: Only plain text headings get automatic links; complex bookmarks remain plain text.
        if paragraph.descendants().any(|node| {
            node.tag_name().namespace() == Some(M)
                || node.tag_name().namespace() == Some(W)
                    && matches!(
                        node.tag_name().name(),
                        "drawing"
                            | "pict"
                            | "object"
                            | "footnoteReference"
                            | "br"
                            | "cr"
                            | "tab"
                            | "noBreakHyphen"
                    )
        }) {
            unknown_slug_seen = true;
            continue;
        }
        if unknown_slug_seen {
            continue;
        }
        let title: String = paragraph
            .descendants()
            .filter(|node| node.has_tag_name((W, "t")))
            .filter(|node| {
                !node.ancestors().any(|parent| {
                    parent.tag_name().namespace() == Some(W)
                        && matches!(
                            parent.tag_name().name(),
                            "del" | "moveFrom" | "drawing" | "object" | "pict"
                        )
                })
            })
            .filter_map(|node| node.text())
            .collect();
        let slug: String = title
            .trim()
            .to_lowercase()
            .chars()
            .filter_map(|ch| {
                if ch.is_alphanumeric() || matches!(ch, '-' | '_') {
                    Some(ch)
                } else if ch.is_whitespace() {
                    Some('-')
                } else {
                    None
                }
            })
            .collect();
        if slug.is_empty() {
            continue;
        }
        let count = headings.entry(slug.clone()).or_default();
        let mut target = if *count == 0 {
            slug.clone()
        } else {
            format!("{slug}-{count}")
        };
        while used_slugs.contains(&target) {
            *count += 1;
            target = format!("{slug}-{count}");
        }
        used_slugs.insert(target.clone());
        *count += 1;
        for bookmark in visible_children(paragraph, false)
            .filter(|node| node.has_tag_name((W, "bookmarkStart")))
        {
            if let Some(name) = bookmark
                .attribute((W, "name"))
                .filter(|name| counts.get(name) == Some(&1))
            {
                result.insert(name, target.clone());
            }
        }
    }
    result
}

fn table(
    out: &mut String,
    table: Node<'_, '_>,
    references: &mut References<'_, '_>,
    warnings: &mut Vec<ConversionWarning>,
    images: &mut Option<&mut ExportImage<'_>>,
    styles: &Styles<'_>,
) -> Result<(), ConversionError> {
    if merged_table(out, table, references, warnings, images, styles)? {
        return Ok(());
    }
    let rows = visible_children(table, false).filter(|n| n.has_tag_name((W, "tr")));
    let cells = |row| visible_children(row, false).filter(|n| n.has_tag_name((W, "tc")));
    let columns = rows
        .clone()
        .map(|row| cells(row).count())
        .max()
        .unwrap_or(0);
    if columns == 0 {
        return Ok(());
    }
    // shortcut: A single row with multi-line cells is treated as a layout table.
    let layout = columns > 1
        && rows.clone().count() == 1
        && rows.clone().next().is_some_and(|row| {
            cells(row).any(|cell| {
                visible_children(cell, true)
                    .filter(|n| n.has_tag_name((W, "p")))
                    .count()
                    > 1
                    || cell
                        .descendants()
                        .any(|node| node.has_tag_name((W, "br")) || node.has_tag_name((W, "cr")))
            })
        });
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    if layout {
        warn(
            warnings,
            "docx_table_simplified",
            "Line breaks in a layout table were flattened.",
        );
        out.push('|');
        for _ in 0..columns {
            out.push_str("  |");
        }
        out.push_str("\n|");
        for _ in 0..columns {
            out.push_str(" --- |");
        }
        out.push('\n');
    }
    for (index, row) in rows.enumerate() {
        if index > 0 {
            out.push('\n');
        }
        out.push('|');
        let mut count = 0;
        for cell in cells(row) {
            if child(cell, "tcPr")
                .is_some_and(|p| child(p, "gridSpan").is_some() || child(p, "vMerge").is_some())
                || visible_children(cell, false).any(|n| n.has_tag_name((W, "tbl")))
            {
                warn(
                    warnings,
                    "docx_table_simplified",
                    "Some table formatting was not preserved.",
                );
            }
            out.push(' ');
            table_cell(out, cell, references, warnings, images, styles, layout)?;
            out.push_str(" |");
            count += 1;
        }
        if count != columns {
            warn(
                warnings,
                "docx_table_simplified",
                "Some table formatting was not preserved.",
            );
        }
        if index == 0 && !layout {
            for _ in count..columns {
                out.push_str("  |");
            }
            out.push_str("\n|");
            for _ in 0..columns {
                out.push_str(" --- |");
            }
        }
        check_size(out)?;
    }
    Ok(())
}

fn table_cell(
    out: &mut String,
    cell: Node<'_, '_>,
    references: &mut References<'_, '_>,
    warnings: &mut Vec<ConversionWarning>,
    images: &mut Option<&mut ExportImage<'_>>,
    styles: &Styles<'_>,
    layout: bool,
) -> Result<(), ConversionError> {
    for (index, paragraph) in visible_children(cell, true)
        .filter(|node| node.has_tag_name((W, "p")))
        .enumerate()
    {
        if index > 0 {
            out.push(' ');
            if !layout {
                warn(
                    warnings,
                    "docx_table_simplified",
                    "Paragraph breaks in a table cell were flattened.",
                );
            }
        }
        let props = child(paragraph, "pPr");
        let style = styles.paragraph(props, warnings);
        let run_style = if props.and_then(|props| value(props, "pStyle")) == Some("TableHeading") {
            style.run.without_inherited_bold()
        } else {
            style.run
        };
        inline(
            out,
            paragraph,
            references,
            warnings,
            MathLayout::Cell,
            images,
            run_style,
        )?;
    }
    Ok(())
}

struct MergedCell<'a, 'i> {
    node: Node<'a, 'i>,
    column: usize,
    colspan: usize,
    rowspan: usize,
}

fn merged_table(
    out: &mut String,
    table: Node<'_, '_>,
    references: &mut References<'_, '_>,
    warnings: &mut Vec<ConversionWarning>,
    images: &mut Option<&mut ExportImage<'_>>,
    styles: &Styles<'_>,
) -> Result<bool, ConversionError> {
    let has_merge = table
        .descendants()
        .any(|node| node.has_tag_name((W, "gridSpan")) || node.has_tag_name((W, "vMerge")));
    if !has_merge {
        return Ok(false);
    }
    // shortcut: Complex cell contents use the existing renderer until HTML math, images and notes are supported.
    if table.descendants().any(|node| {
        node.has_tag_name((W, "tbl")) && node != table
            || node.has_tag_name((W, "drawing"))
            || node.has_tag_name((W, "pict"))
            || node.has_tag_name((W, "object"))
            || node.has_tag_name((W, "footnoteReference"))
            || node.has_tag_name((M, "oMath"))
            || node.has_tag_name((M, "oMathPara"))
    }) {
        return Ok(false);
    }
    let mut grid: Vec<Vec<MergedCell<'_, '_>>> = Vec::new();
    let mut active: HashMap<usize, (usize, usize, usize)> = HashMap::new();
    let mut expected_width = None;
    let mut total_cells = 0usize;
    for row in visible_children(table, false).filter(|node| node.has_tag_name((W, "tr"))) {
        if child(row, "trPr").is_some_and(|props| {
            child(props, "gridBefore").is_some() || child(props, "gridAfter").is_some()
        }) {
            return Ok(false);
        }
        let row_index = grid.len();
        grid.push(Vec::new());
        let mut next_active = HashMap::new();
        let mut column = 0usize;
        for cell in visible_children(row, false).filter(|node| node.has_tag_name((W, "tc"))) {
            total_cells += 1;
            let props = child(cell, "tcPr");
            let span = match props.and_then(|props| child(props, "gridSpan")) {
                None => 1,
                Some(span) => match span
                    .attribute((W, "val"))
                    .and_then(|v| v.parse::<usize>().ok())
                {
                    Some(span @ 1..=512) => span,
                    _ => return Ok(false),
                },
            };
            if column + span > 512 || total_cells > 10_000 {
                return Ok(false);
            }
            let merge = props.and_then(|props| child(props, "vMerge"));
            let continuation = match merge.map(|node| node.attribute((W, "val"))) {
                None | Some(Some("restart")) => false,
                Some(None | Some("continue")) => true,
                _ => return Ok(false),
            };
            if continuation {
                if cell.descendants().any(|node| {
                    node.has_tag_name((W, "t")) && !node.text().unwrap_or_default().is_empty()
                        || node.tag_name().namespace() == Some(W)
                            && matches!(
                                node.tag_name().name(),
                                "tab" | "br" | "cr" | "noBreakHyphen" | "bookmarkStart"
                            )
                }) {
                    return Ok(false);
                }
                let Some(&(origin_row, origin_cell, width)) = active.get(&column) else {
                    return Ok(false);
                };
                if width != span {
                    return Ok(false);
                }
                grid[origin_row][origin_cell].rowspan += 1;
                next_active.insert(column, (origin_row, origin_cell, span));
            } else {
                let cell_index = grid[row_index].len();
                grid[row_index].push(MergedCell {
                    node: cell,
                    column,
                    colspan: span,
                    rowspan: 1,
                });
                if merge.is_some() {
                    next_active.insert(column, (row_index, cell_index, span));
                }
            }
            column += span;
        }
        if column == 0 || expected_width.is_some_and(|width| width != column) {
            return Ok(false);
        }
        expected_width = Some(column);
        active = next_active;
    }
    if grid.is_empty() {
        return Ok(false);
    }
    let columns = expected_width.unwrap_or(0);
    if grid.len().saturating_mul(columns) > 10_000 {
        return Ok(false);
    }
    let mut rows = vec![vec![None; columns]; grid.len()];
    for (row_index, row) in grid.iter().enumerate() {
        for (cell_index, cell) in row.iter().enumerate() {
            for grid_row in rows.iter_mut().skip(row_index).take(cell.rowspan) {
                for slot in grid_row.iter_mut().skip(cell.column).take(cell.colspan) {
                    if slot.replace((row_index, cell_index)).is_some() {
                        return Ok(false);
                    }
                }
            }
        }
    }
    if rows.iter().any(|row| row.iter().any(Option::is_none)) {
        return Ok(false);
    }
    let mut rendered = Vec::new();
    for row in &grid {
        let mut rendered_row = Vec::new();
        for cell in row {
            let mut markdown = String::new();
            table_cell(
                &mut markdown,
                cell.node,
                references,
                warnings,
                images,
                styles,
                false,
            )?;
            rendered_row.push(markdown);
        }
        rendered.push(rendered_row);
    }
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    for (row_index, row) in rows.iter().enumerate() {
        if row_index > 0 {
            out.push('\n');
        }
        out.push('|');
        for &(origin_row, origin_cell) in row.iter().flatten() {
            out.push(' ');
            out.push_str(&rendered[origin_row][origin_cell]);
            out.push_str(" |");
            check_size(out)?;
        }
        if row_index == 0 {
            out.push_str("\n|");
            for _ in 0..columns {
                out.push_str(" --- |");
            }
        }
    }
    warn(
        warnings,
        "docx_table_simplified",
        "Merged cells were expanded into repeated Markdown cells.",
    );
    check_size(out)?;
    Ok(true)
}

fn inline(
    out: &mut String,
    paragraph: Node<'_, '_>,
    references: &mut References<'_, '_>,
    warnings: &mut Vec<ConversionWarning>,
    math_layout: MathLayout,
    images: &mut Option<&mut ExportImage<'_>>,
    style: RunStyle<'_, '_>,
) -> Result<(), ConversionError> {
    for node in visible_children(paragraph, false) {
        if node.has_tag_name((W, "r")) {
            run(
                out,
                node,
                warnings,
                images,
                style,
                math_layout,
                &mut references.footnotes,
            )?;
        } else if node.has_tag_name((M, "oMath")) || node.has_tag_name((M, "oMathPara")) {
            math(out, node, math_layout, warnings)?;
        } else if node.has_tag_name((W, "hyperlink")) {
            let url = node
                .attribute((R, "id"))
                .and_then(|id| references.links.get(id).copied())
                .filter(|url| crate::markdown::safe_external_link(url));
            let anchor = node
                .attribute((W, "anchor"))
                .and_then(|name| references.anchors.get(name));
            if url.is_some() || anchor.is_some() {
                out.push('[');
            }
            for child in visible_children(node, false).filter(|n| n.has_tag_name((W, "r"))) {
                run(
                    out,
                    child,
                    warnings,
                    images,
                    style,
                    math_layout,
                    &mut references.footnotes,
                )?;
            }
            if url.is_some() || anchor.is_some() {
                out.push_str("](");
                if let Some(url) = url {
                    push_limited(out, url, push_docx_destination)?;
                } else if let Some(anchor) = anchor {
                    out.push('#');
                    out.push_str(anchor);
                }
                out.push(')');
                check_size(out)?;
            } else {
                warn(
                    warnings,
                    "docx_skipped_link",
                    "A hyperlink target is missing or unsupported.",
                );
            }
        }
    }
    Ok(())
}

fn math(
    out: &mut String,
    node: Node<'_, '_>,
    layout: MathLayout,
    warnings: &mut Vec<ConversionWarning>,
) -> Result<(), ConversionError> {
    let fragment = &node.document().input_text()[node.range()];
    let latex = mt_omml::parse(fragment)
        .ok()
        .map(|formula| mt_tex::to_latex_standard(&formula));
    let Some(latex) = latex.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        out.push_str(r"\[Unsupported formula\]");
        warn(
            warnings,
            "docx_math_unsupported",
            "A Word formula could not be converted to LaTeX.",
        );
        return check_size(out);
    };

    let latex = normalize_simple_formula(latex);
    let display = node.has_tag_name((M, "oMathPara"));
    if display && matches!(layout, MathLayout::Paragraph) {
        if !out.is_empty() && !out.ends_with("\n\n") {
            out.push_str("\n\n");
        }
        out.push_str("$$\n");
        out.push_str(&latex);
        out.push_str("\n$$\n\n");
    } else {
        push_inline_math(out, &latex, matches!(layout, MathLayout::Cell), display);
    }
    check_size(out)
}

fn normalize_simple_formula(latex: &str) -> String {
    // shortcut: Only normalize the known minus spelling; complex TeX keeps the library output.
    if !latex.contains(r"\mathbin {−}")
        || [r"\text", r"\operatorname", r"\begin", r"\verb"]
            .iter()
            .any(|part| latex.contains(part))
    {
        return latex.to_owned();
    }
    let input = latex.replace(r"\mathbin {−}", "-");
    let mut result = String::new();
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.clone().take(2).collect::<String>() == "pm" {
            let mut probe = chars.clone();
            probe.next();
            probe.next();
            if probe.peek().is_none_or(|next| !next.is_ascii_alphabetic()) {
                chars.next();
                chars.next();
                while result.ends_with(' ') {
                    result.pop();
                }
                if !result.is_empty() && !result.ends_with(['{', '(', '[']) {
                    result.push(' ');
                }
                result.push_str(r"\pm");
                while chars.peek() == Some(&' ') {
                    chars.next();
                }
                if chars
                    .peek()
                    .is_some_and(|next| !matches!(next, '}' | ')' | ']'))
                {
                    result.push(' ');
                }
                continue;
            }
        }
        if ch == '=' || ch == '-' {
            let previous = result.chars().rev().find(|c| !c.is_whitespace());
            let unary = ch == '-'
                && previous
                    .is_none_or(|c| matches!(c, '{' | '(' | '[' | '=' | '+' | '-' | '^' | '_'));
            if !unary && previous != Some('\\') {
                while result.ends_with(' ') {
                    result.pop();
                }
                if !result.is_empty() {
                    result.push(' ');
                }
                result.push(ch);
                while chars.peek() == Some(&' ') {
                    chars.next();
                }
                if chars.peek().is_some() {
                    result.push(' ');
                }
                continue;
            }
        }
        result.push(ch);
    }
    result
}

#[cfg(test)]
mod formula_tests {
    use super::normalize_simple_formula;

    #[test]
    fn normalizes_binary_and_unary_minus_without_reordering() {
        let input = r"x=\frac{\mathbin {−}b\pm \sqrt{b^2\mathbin {−}4ac}}{2a}";
        let output = normalize_simple_formula(input);
        assert_eq!(output, r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}");
        assert_eq!(
            mt_tex::parse(&input.replace('−', "-")).unwrap(),
            mt_tex::parse(&output).unwrap()
        );
        assert_eq!(
            normalize_simple_formula(r"\text{a\mathbin {−}b}"),
            r"\text{a\mathbin {−}b}"
        );
        assert_eq!(normalize_simple_formula(r"x^-2\mathbin {−}y"), r"x^-2 - y");
    }
}

fn run(
    out: &mut String,
    run: Node<'_, '_>,
    warnings: &mut Vec<ConversionWarning>,
    images: &mut Option<&mut ExportImage<'_>>,
    style: RunStyle<'_, '_>,
    layout: MathLayout,
    footnotes: &mut Footnotes<'_, '_>,
) -> Result<(), ConversionError> {
    let start = out.len();
    let props = child(run, "rPr");
    let emphasis = style.emphasis(props, warnings);
    if matches!(
        props.and_then(|p| value(p, "vertAlign")),
        Some("superscript" | "subscript")
    ) {
        warn(
            warnings,
            "docx_inline_format_simplified",
            "Superscript or subscript formatting was omitted.",
        );
    }
    for node in run
        .children()
        .filter(|n| n.tag_name().namespace() == Some(W))
    {
        match node.tag_name().name() {
            "t" => {
                let text = node.text().unwrap_or_default();
                if !matches!(layout, MathLayout::Paragraph) && text.contains(['\n', '\r']) {
                    warn(
                        warnings,
                        "docx_inline_format_simplified",
                        "A line break was flattened inside a list, heading or table cell.",
                    );
                    push_limited(out, text, push_docx_inline_text)?;
                } else {
                    push_limited(out, text, push_docx_text)?;
                }
            }
            "drawing" | "pict" | "object" => {
                let Some(export) = images.as_deref_mut() else {
                    continue;
                };
                drawing(out, node, export, warnings)?;
            }
            "footnoteReference" => footnotes.reference(out, node, warnings)?,
            "footnoteRef" => footnotes.after_marker = true,
            "tab" if std::mem::take(&mut footnotes.after_marker) => continue,
            "tab" => out.push_str("&#9;"),
            "br" | "cr" => {
                if matches!(layout, MathLayout::Paragraph) {
                    out.push_str("  \n");
                } else {
                    out.push(' ');
                    warn(
                        warnings,
                        "docx_inline_format_simplified",
                        "A line break was flattened inside a list, heading or table cell.",
                    );
                }
            }
            "noBreakHyphen" => out.push('\u{2011}'),
            _ => continue,
        }
        if node.tag_name().name() != "footnoteRef" {
            footnotes.after_marker = false;
        }
        check_size(out)?;
    }
    if out.len() > start && (emphasis.bold || emphasis.italic) {
        let content = &out[start..];
        let trimmed = content.trim_matches(char::is_whitespace);
        let trailing_space = content.len() > content.trim_end_matches(char::is_whitespace).len();
        let prior_marker = out[..start].ends_with('*');
        let safe_start = trimmed.chars().next().is_some_and(char::is_alphanumeric);
        let last_run = !run.next_siblings().skip(1).any(|node| {
            node.is_element()
                && !node.has_tag_name((W, "bookmarkEnd"))
                && !node.has_tag_name((W, "proofErr"))
        });
        let safe_end =
            trimmed.chars().last().is_some_and(char::is_alphanumeric) || trailing_space || last_run;
        if safe_start && safe_end && !prior_marker && !trimmed.contains(['\n', '[', ']', '`']) {
            let leading = content.len() - content.trim_start_matches(char::is_whitespace).len();
            let trailing = content.len() - content.trim_end_matches(char::is_whitespace).len();
            let marker = match (emphasis.bold, emphasis.italic) {
                (true, true) => "***",
                (true, false) => "**",
                _ => "*",
            };
            let end = out.len() - trailing;
            out.insert_str(end, marker);
            out.insert_str(start + leading, marker);
        } else {
            warn(
                warnings,
                "docx_inline_format_simplified",
                "Some inline formatting was omitted.",
            );
        }
    }
    check_size(out)
}

fn drawing(
    out: &mut String,
    node: Node<'_, '_>,
    export: &mut ExportImage<'_>,
    warnings: &mut Vec<ConversionWarning>,
) -> Result<(), ConversionError> {
    let alt = node
        .descendants()
        .find(|n| n.has_tag_name((WP, "docPr")))
        .and_then(|n| {
            n.attribute("descr")
                .filter(|s| !s.trim().is_empty())
                .or_else(|| n.attribute("title"))
        })
        .unwrap_or_default();
    let mut saved = false;
    let mut skipped = false;
    for reference in node.descendants().filter(|n| n.has_tag_name((A, "blip"))) {
        let path = match reference.attribute((R, "embed")) {
            Some(id) => export(id)?,
            None => None,
        };
        if let Some(path) = path {
            out.push_str("![");
            push_description(out, alt)?;
            out.push_str("](");
            push_limited(out, &path, push_destination)?;
            out.push(')');
            check_size(out)?;
            saved = true;
        } else {
            skipped = true;
        }
    }
    if !saved || skipped {
        warn(
            warnings,
            "docx_skipped_image",
            "A drawing could not be exported as an embedded PNG.",
        );
    }
    if !saved {
        if alt.trim().is_empty() {
            out.push_str(r"\[Image unavailable\]");
        } else {
            push_description(out, alt)?;
        }
    }
    Ok(())
}

fn push_docx_text(out: &mut String, text: &str) {
    let start = out.len();
    push_text(out, text);
    let fixed = out[start..].replace("<br>", "  \n").replace(" \\$ ", " $ ");
    out.replace_range(start.., &fixed);
}

fn push_docx_inline_text(out: &mut String, text: &str) {
    let start = out.len();
    push_docx_text(out, text);
    let fixed = out[start..].replace("  \n", " ");
    out.replace_range(start.., &fixed);
}

fn push_docx_destination(out: &mut String, destination: &str) {
    let start = out.len();
    push_destination(out, destination);
    if !destination.contains(';') {
        let fixed = out[start..].replace("&amp;", "&");
        out.replace_range(start.., &fixed);
    }
}

fn push_description(out: &mut String, text: &str) -> Result<(), ConversionError> {
    for (index, word) in text.split_whitespace().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        push_limited(out, word, push_text)?;
    }
    Ok(())
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.has_tag_name((W, name)))
}

fn visible_children<'a, 'i>(
    parent: Node<'a, 'i>,
    flatten_tables: bool,
) -> impl Iterator<Item = Node<'a, 'i>> + Clone {
    let mut children = parent.children();
    let mut parents = Vec::new();
    std::iter::from_fn(move || {
        loop {
            let Some(node) = children.next() else {
                children = parents.pop()?;
                continue;
            };
            if !node.is_element() {
                continue;
            }
            if node.tag_name().namespace() != Some(W) {
                return Some(node);
            }
            let visible = match node.tag_name().name() {
                "sdt" => child(node, "sdtContent"),
                "fldSimple" | "ins" | "moveTo" => Some(node),
                "del" | "moveFrom" => None,
                "tbl" | "tr" | "tc" if flatten_tables => Some(node),
                _ => return Some(node),
            };
            if let Some(visible) = visible {
                parents.push(std::mem::replace(&mut children, visible.children()));
            }
        }
    })
}

fn value<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(node, name)?.attribute((W, "val"))
}

fn elements<'a, 'i>(
    doc: Option<&'a Document<'i>>,
    ns: &'a str,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    doc.into_iter()
        .flat_map(|doc| doc.root_element().children())
        .filter(move |n| n.has_tag_name((ns, name)))
}

fn push_limited(
    out: &mut String,
    text: &str,
    push: fn(&mut String, &str),
) -> Result<(), ConversionError> {
    if crate::markdown::push_limited(out, text, MAX_MARKDOWN_BYTES, push) {
        Ok(())
    } else {
        Err(invalid("DOCX Markdown exceeds 64 MiB."))
    }
}

fn check_size(markdown: &str) -> Result<(), ConversionError> {
    if markdown.len() > MAX_MARKDOWN_BYTES {
        return Err(invalid("DOCX Markdown exceeds 64 MiB."));
    }
    Ok(())
}

fn hyperlinks<'a>(rels: Option<&'a Document<'_>>) -> HashMap<&'a str, &'a str> {
    elements(rels, PACKAGE_R, "Relationship")
        .filter(|n| {
            n.attribute("TargetMode") == Some("External")
                && n.attribute("Type")
                    .is_some_and(|t| t.ends_with("/hyperlink"))
        })
        .filter_map(|n| Some((n.attribute("Id")?, n.attribute("Target")?)))
        .collect()
}
