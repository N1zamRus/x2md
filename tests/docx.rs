use std::io::{self, Cursor, Read, Write};
use tempfile::{NamedTempFile, tempdir};
use x2md::{
    ConversionError, FileFormat, Ocr, OcrMode, Source, convert, convert_docx_to_with_images,
    convert_to,
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const MAIN: &str = "word/document.xml";
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const RELS: &str = "word/_rels/document.xml.rels";
const PACKAGE_R: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\0\0\0\0\x3a\x7e\x9b\x55\0\0\0\x0aIDAT\x78\x9c\x63\x60\0\0\0\x02\0\x01\x48\xaf\xa4\x71\0\0\0\0IEND\xae\x42\x60\x82";
const DRAWING: &str = r#"<w:drawing><wp:inline><wp:docPr descr="Plot [1]"/><a:blip r:embed="rImage"/></wp:inline></w:drawing>"#;

fn zip(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for &(name, text) in parts {
        zip.start_file(name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn docx(body: &str, parts: &[(&str, &str)]) -> Vec<u8> {
    let document = format!(
        r#"<w:document xmlns:w="{W}" xmlns:r="{R}" xmlns:m="{M}" xmlns:a="{A}" xmlns:wp="{WP}"><w:body>{body}</w:body></w:document>"#
    );
    let mut entries = vec![(MAIN, document.as_str())];
    entries.extend_from_slice(parts);
    zip(&entries)
}

fn links(target: &str) -> String {
    format!(
        r#"<Relationships xmlns="{PACKAGE_R}">
        <Relationship Id="rId1" Type="{R}/hyperlink" Target="{target}" TargetMode="External"/>
    </Relationships>"#
    )
}

fn image_fixture(body: &str, relationships: &str, data: Option<&[u8]>) -> Vec<u8> {
    let rels = format!(r#"<Relationships xmlns="{PACKAGE_R}">{relationships}</Relationships>"#);
    let bytes = docx(body, &[(RELS, &rels)]);
    let Some(data) = data else { return bytes };
    let mut zip = ZipWriter::new_append(Cursor::new(bytes)).unwrap();
    zip.start_file(
        "word/media/plot.png",
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
    )
    .unwrap();
    zip.write_all(data).unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn converts_docx_structure_in_document_order_from_each_source() {
    let styles = format!(
        r#"<w:styles xmlns:w="{W}">
        <w:style w:styleId="Heading2"><w:name w:val="heading 2"/></w:style>
        <w:style w:styleId="ListBullet"><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style>
    </w:styles>"#
    );
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}">
        <w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
        <w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
        <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
    </w:numbering>"#
    );
    let bytes = docx(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Project heading</w:t></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="ListBullet"/></w:pPr><w:r><w:t>First item</w:t></w:r></w:p>
        <w:p><w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Ordered item</w:t></w:r></w:p>
        <w:p><w:hyperlink r:id="rId1"><w:r><w:t>Reference</w:t></w:r></w:hyperlink></w:p>
        <w:tbl>
          <w:tr>
            <w:tc><w:p><w:r><w:t>Name</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>Value</w:t></w:r></w:p></w:tc>
          </w:tr>
          <w:tr>
            <w:tc><w:p><w:r><w:t>Size</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>Small</w:t></w:r></w:p></w:tc>
          </w:tr>
        </w:tbl>
        <w:p><w:r><w:t>Tail paragraph</w:t></w:r></w:p>"#,
        &[
            ("word/styles.xml", &styles),
            ("word/numbering.xml", &numbering),
            (RELS, &links("https://example.invalid/docx")),
        ],
    );
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(&bytes).unwrap();
    let mut reader = bytes[..10].chain(&bytes[10..]);
    for source in [
        file.path().into(),
        bytes.as_slice().into(),
        Source::Reader(&mut reader),
    ] {
        let document = convert(source, FileFormat::Docx, Ocr::default()).unwrap();
        assert_eq!(
            document.markdown,
            concat!(
                "## Project heading\n\n- First item\n1. Ordered item\n\n",
                "[Reference](https://example.invalid/docx)\n\n",
                "| Name | Value |\n| --- | --- |\n| Size | Small |\n\nTail paragraph\n",
            )
        );
        assert_eq!(document.report.source_format, FileFormat::Docx);
        assert!(document.report.warnings.is_empty());
    }
}

#[test]
fn preserves_literal_text_and_links_in_markdown_cells() {
    let bytes = docx(
        r#"<w:p><w:r><w:t>**literal stars** &lt;tag&gt;</w:t></w:r></w:p>
        <w:p><w:r><w:t>1. Not a list</w:t></w:r></w:p>
        <w:tbl>
          <w:tr><w:tc><w:p><w:r><w:t>A | B</w:t></w:r></w:p></w:tc></w:tr>
          <w:tr><w:tc><w:p><w:r><w:t>First</w:t><w:br/><w:t>line</w:t></w:r></w:p>
            <w:p><w:hyperlink r:id="rId1"><w:r><w:t>A [link]</w:t></w:r></w:hyperlink></w:p>
          </w:tc></w:tr>
        </w:tbl>"#,
        &[(RELS, &links("https://example.invalid/a_(b)?x=1&amp;y=2"))],
    );
    let document = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        document.markdown,
        concat!(
            "\\*\\*literal stars\\*\\* &lt;tag&gt;\n\n1\\. Not a list\n\n",
            "| A \\| B |\n| --- |\n",
            "| First line [A \\[link\\]](https://example.invalid/a_\\(b\\)?x=1&y=2) |\n",
        )
    );
}

#[test]
fn preserves_link_destinations_that_resemble_html_entities() {
    let bytes = docx(
        r#"<w:p><w:hyperlink r:id="rId1"><w:r><w:t>Link</w:t></w:r></w:hyperlink></w:p>"#,
        &[(RELS, &links("https://example.invalid/?a=1&amp;copy;"))],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    let target = pulldown_cmark::Parser::new(&result.markdown).find_map(|event| match event {
        pulldown_cmark::Event::Start(pulldown_cmark::Tag::Link { dest_url, .. }) => {
            Some(dest_url.into_string())
        }
        _ => None,
    });
    assert_eq!(
        target.as_deref(),
        Some("https://example.invalid/?a=1&copy;")
    );
}

#[test]
fn keeps_visible_controls_fields_and_revisions_in_order() {
    let bytes = docx(
        r#"<w:p><w:r><w:t>Total: </w:t></w:r>
          <w:sdt><w:sdtPr><w:alias w:val="Amount"/></w:sdtPr><w:sdtContent>
            <w:fldSimple w:instr=" MERGEFIELD amount "><w:r><w:t>100</w:t></w:r></w:fldSimple>
          </w:sdtContent></w:sdt>
          <w:del><w:r><w:delText> USD</w:delText></w:r></w:del>
          <w:ins><w:r><w:t> EUR</w:t></w:r></w:ins>
        </w:p>
        <w:sdt><w:sdtContent><w:p><w:hyperlink r:id="rId1">
          <w:ins><w:r><w:t>Reference</w:t></w:r></w:ins>
        </w:hyperlink></w:p></w:sdtContent></w:sdt>
        <w:tbl><w:sdt><w:sdtContent><w:tr><w:sdt><w:sdtContent><w:tc>
          <w:sdt><w:sdtContent><w:p><w:r><w:t>Table value</w:t></w:r></w:p></w:sdtContent></w:sdt>
        </w:tc></w:sdtContent></w:sdt></w:tr></w:sdtContent></w:sdt></w:tbl>
        <w:p><w:r><w:t>End.</w:t></w:r></w:p>"#,
        &[(RELS, &links("https://example.invalid/docx"))],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        doc.markdown,
        "Total: 100 EUR\n\n[Reference](https://example.invalid/docx)\n\n| Table value |\n| --- |\n\nEnd.\n"
    );
    assert!(doc.report.warnings.is_empty());
}

#[test]
fn avoids_raw_html_in_project_docx_outputs() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("e2e/fixtures/docx");
    for case in [
        "footnotes",
        "formulas",
        "merged-cells",
        "multilingual-report",
        "nested-lists",
    ] {
        let result = convert(
            root.join(case).join("input.docx"),
            FileFormat::Docx,
            Ocr::default(),
        )
        .unwrap();
        let events =
            pulldown_cmark::Parser::new_ext(&result.markdown, pulldown_cmark::Options::all());
        assert!(
            !events.into_iter().any(|e| matches!(
                e,
                pulldown_cmark::Event::Html(_) | pulldown_cmark::Event::InlineHtml(_)
            )),
            "{case}: {}",
            result.markdown
        );
    }
}

#[test]
fn uses_unique_markdown_heading_anchors() {
    let styles = format!(
        r#"<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style></w:styles>"#
    );
    let bytes = docx(
        r#"<w:p><w:hyperlink w:anchor="one"><w:r><w:t>First</w:t></w:r></w:hyperlink><w:r><w:t> </w:t></w:r><w:hyperlink w:anchor="two"><w:r><w:t>Second</w:t></w:r></w:hyperlink></w:p>
        <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:bookmarkStart w:id="1" w:name="one"/><w:r><w:t>Target</w:t></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:bookmarkStart w:id="2" w:name="two"/><w:r><w:t>Target</w:t></w:r></w:p>"#,
        &[("word/styles.xml", &styles)],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        result.markdown,
        "[First](#target) [Second](#target-1)\n\n# Target\n\n# Target\n"
    );
    assert!(result.report.warnings.is_empty());
}

#[test]
fn skips_links_after_a_heading_with_an_unpredictable_slug() {
    let styles = format!(
        r#"<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style></w:styles>"#
    );
    let bytes = docx(
        r#"<w:p><w:hyperlink w:anchor="target"><w:r><w:t>Link</w:t></w:r></w:hyperlink></w:p>
        <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t><w:br/></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:bookmarkStart w:id="1" w:name="target"/><w:r><w:t>Title</w:t></w:r></w:p>"#,
        &[("word/styles.xml", &styles)],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert!(result.markdown.starts_with("Link\n"));
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.code == "docx_skipped_link")
    );
}

#[test]
fn heading_anchor_ignores_deleted_text() {
    let styles = format!(
        r#"<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style></w:styles>"#
    );
    let bytes = docx(
        r#"<w:p><w:hyperlink w:anchor="target"><w:r><w:t>Link</w:t></w:r></w:hyperlink></w:p>
        <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:bookmarkStart w:id="1" w:name="target"/><w:del><w:r><w:t>Deleted</w:t></w:r></w:del><w:r><w:t>Title</w:t></w:r></w:p>"#,
        &[("word/styles.xml", &styles)],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(result.markdown, "[Link](#title)\n\n# Title\n");
}

#[test]
fn preserves_valid_internal_links_without_inventing_missing_anchors() {
    let styles = format!(
        r#"<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style></w:styles>"#
    );
    let bytes = docx(
        r##"<w:p><w:hyperlink w:anchor="section1"><w:r><w:t>Contents</w:t></w:r></w:hyperlink></w:p>
        <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:bookmarkStart w:id="1" w:name="section1"/><w:r><w:t>Target</w:t></w:r><w:bookmarkEnd w:id="1"/></w:p>
        <w:p><w:hyperlink w:anchor="missing"><w:r><w:t>Missing</w:t></w:r></w:hyperlink></w:p>"##,
        &[("word/styles.xml", &styles)],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        result.markdown,
        "[Contents](#target)\n\n# Target\n\nMissing\n"
    );
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.code == "docx_skipped_link")
    );
}

#[test]
fn rejects_ambiguous_or_unsafe_bookmark_targets() {
    let bytes = docx(
        r#"<w:p><w:hyperlink w:anchor="duplicate"><w:r><w:t>Label</w:t></w:r></w:hyperlink></w:p>
        <w:p><w:bookmarkStart w:id="1" w:name="duplicate"/><w:r><w:t>One</w:t></w:r></w:p>
        <w:p><w:bookmarkStart w:id="2" w:name="duplicate"/><w:r><w:t>Two</w:t></w:r></w:p>
        <w:p><w:hyperlink w:anchor="bad&amp;name"><w:r><w:t>Unsafe</w:t></w:r></w:hyperlink>
        <w:bookmarkStart w:id="3" w:name="bad&amp;name"/></w:p>"#,
        &[],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert!(!result.markdown.contains("<a id="));
    assert!(!result.markdown.contains("](#"));
    assert!(result.markdown.contains("Label"));
    assert!(result.markdown.contains("Unsafe"));
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.code == "docx_skipped_link")
    );
}

#[test]
fn limits_expanded_merged_table_size() {
    let row = r#"<w:tr><w:tc><w:tcPr><w:gridSpan w:val="512"/></w:tcPr><w:p><w:r><w:t>Value</w:t></w:r></w:p></w:tc></w:tr>"#;
    let bytes = docx(&format!("<w:tbl>{}</w:tbl>", row.repeat(20)), &[]);
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(result.markdown.matches("Value").count(), 20);
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.code == "docx_table_simplified")
    );
}

#[test]
fn expands_horizontal_and_vertical_merges_in_markdown() {
    let bytes = docx(
        r#"<w:tbl>
          <w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>Team &amp; &lt;script&gt; </w:t></w:r><w:hyperlink r:id="rId1"><w:r><w:t>Reference</w:t></w:r></w:hyperlink></w:p></w:tc>
            <w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Results</w:t></w:r></w:p></w:tc></w:tr>
          <w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>Q1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Q2</w:t></w:r></w:p></w:tc></w:tr>
        </w:tbl>"#,
        &[(RELS, &links("https://example.invalid/docx"))],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        result.markdown,
        concat!(
            "| Team &amp; &lt;script&gt; [Reference](https://example.invalid/docx) | Results | Results |\n",
            "| --- | --- | --- |\n",
            "| Team &amp; &lt;script&gt; [Reference](https://example.invalid/docx) | Q1 | Q2 |\n"
        )
    );
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.code == "docx_table_simplified")
    );
}

#[test]
fn warns_and_keeps_text_when_a_merge_continuation_contains_text() {
    let bytes = docx(
        r#"<w:tbl><w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>First</w:t></w:r></w:p></w:tc></w:tr>
        <w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p><w:r><w:t>Also present</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        &[],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert!(result.markdown.contains("First"));
    assert!(result.markdown.contains("Also present"));
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.code == "docx_table_simplified")
    );
}

#[test]
fn converts_checkbox_symbols_in_inherited_bullet_styles() {
    let styles = format!(
        r#"<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:styleId="ListBullet"><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style></w:styles>"#
    );
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let bytes = docx(
        r#"<w:p><w:pPr><w:pStyle w:val="ListBullet"/></w:pPr><w:r><w:t>☑ Отмечено</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="ListBullet"/></w:pPr><w:r><w:t>☐ Не отмечено</w:t></w:r></w:p>"#,
        &[
            ("word/styles.xml", &styles),
            ("word/numbering.xml", &numbering),
        ],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(result.markdown, "- [x] Отмечено\n- [ ] Не отмечено\n");
}

#[test]
fn converts_checkbox_symbols_in_bullet_items_to_task_lists() {
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0">
        <w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl>
        <w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl>
        </w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
        <w:abstractNum w:abstractNumId="2"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>
        <w:num w:numId="2"><w:abstractNumId w:val="2"/></w:num></w:numbering>"#
    );
    let item = |id, level, text| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:numId w:val="{id}"/><w:ilvl w:val="{level}"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let body = [
        item(1, 0, "☑ Done"),
        item(1, 1, "☐ Nested"),
        item(1, 0, "☒ Checked"),
        item(2, 0, "☑ Numbered"),
    ]
    .concat();
    let bytes = docx(&body, &[("word/numbering.xml", &numbering)]);
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        result.markdown,
        "- [x] Done\n  - [ ] Nested\n- [x] Checked\n1. ☑ Numbered\n"
    );
    assert!(result.report.warnings.is_empty());
}

#[test]
fn groups_consecutive_checkbox_paragraphs_without_changing_single_symbols() {
    let bytes = docx(
        r#"<w:p><w:r><w:t>☑ Done</w:t></w:r></w:p>
        <w:p><w:r><w:t xml:space="preserve">☐ </w:t></w:r><w:r><w:t>Open</w:t></w:r></w:p>
        <w:p><w:r><w:t>Separator</w:t></w:r></w:p>
        <w:p><w:r><w:t>☑ Single</w:t></w:r></w:p>"#,
        &[],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        result.markdown,
        "- [x] Done\n- [ ] Open\n\nSeparator\n\n☑ Single\n"
    );
}

#[test]
fn honours_word_list_restart_policies() {
    for (restart, expected_last) in [("0", "      3. H"), ("1", "      1. H")] {
        let numbering = format!(
            r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0">
          <w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
          <w:lvl w:ilvl="1"><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2."/></w:lvl>
          <w:lvl w:ilvl="2"><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2.%3."/><w:lvlRestart w:val="{restart}"/></w:lvl>
          </w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
        );
        let paragraph = |level, text| {
            format!(
                r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
            )
        };
        let body = [
            (0, "A"),
            (1, "B"),
            (2, "C"),
            (1, "D"),
            (2, "E"),
            (0, "F"),
            (1, "G"),
            (2, "H"),
        ]
        .into_iter()
        .map(|(level, text)| paragraph(level, text))
        .collect::<String>();
        let bytes = docx(&body, &[("word/numbering.xml", &numbering)]);
        let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
        assert!(
            result.markdown.contains("      2. E"),
            "{}",
            result.markdown
        );
        assert!(
            result.markdown.contains(expected_last),
            "{}",
            result.markdown
        );
        assert!(
            result
                .report
                .warnings
                .iter()
                .any(|w| w.code == "docx_list_simplified")
        );
    }
}

#[test]
fn composite_list_keeps_inline_links_notes_and_images_parseable() {
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0">
      <w:lvl w:ilvl="0"><w:start w:val="3"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
      <w:lvl w:ilvl="1"><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2."/></w:lvl>
      <w:lvl w:ilvl="2"><w:numFmt w:val="bullet"/></w:lvl>
      </w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let notes = format!(
        r#"<w:footnotes xmlns:w="{W}"><w:footnote w:id="1"><w:p><w:r><w:t>Note</w:t></w:r></w:p></w:footnote></w:footnotes>"#
    );
    let body = format!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Parent</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Child</w:t></w:r>
      <w:hyperlink r:id="rId1"><w:r><w:t>Link</w:t></w:r></w:hyperlink><w:r><w:footnoteReference w:id="1"/>{DRAWING}</w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="2"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>☑ Task</w:t></w:r></w:p>"#
    );
    let bytes = image_fixture(
        &body,
        &format!(
            r#"<Relationship Id="rImage" Type="{R}/image" Target="media/plot.png"/><Relationship Id="rId1" Type="{R}/hyperlink" Target="https://example.invalid/" TargetMode="External"/>"#
        ),
        Some(PNG),
    );
    let mut zip = ZipWriter::new_append(Cursor::new(bytes)).unwrap();
    for (name, value) in [
        ("word/numbering.xml", &numbering),
        ("word/footnotes.xml", &notes),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(value.as_bytes()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let mut output = Vec::new();
    let report =
        convert_docx_to_with_images(bytes.as_slice(), Ocr::default(), &mut output, |_, image| {
            let mut saved = Vec::new();
            io::copy(image, &mut saved)?;
            assert_eq!(saved, PNG);
            Ok("images/plot.png".into())
        })
        .unwrap();
    let markdown = String::from_utf8(output).unwrap();
    let options =
        pulldown_cmark::Options::ENABLE_FOOTNOTES | pulldown_cmark::Options::ENABLE_TASKLISTS;
    let events: Vec<_> = pulldown_cmark::Parser::new_ext(&markdown, options).collect();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, pulldown_cmark::Event::Start(pulldown_cmark::Tag::Strong)))
    );
    assert!(events.iter().any(|e| matches!(e, pulldown_cmark::Event::Start(pulldown_cmark::Tag::Link { dest_url, .. }) if dest_url.as_ref() == "https://example.invalid/")));
    assert!(events.iter().any(|e| matches!(e, pulldown_cmark::Event::Start(pulldown_cmark::Tag::Image { dest_url, .. }) if dest_url.as_ref() == "images/plot.png")));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, pulldown_cmark::Event::TaskListMarker(true)))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, pulldown_cmark::Event::FootnoteReference(_)))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == "docx_list_simplified")
    );
}

#[test]
fn simplifies_roman_and_alphabetic_labels_to_ordered_lists() {
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0">
      <w:lvl w:ilvl="0"><w:start w:val="4"/><w:numFmt w:val="upperRoman"/><w:lvlText w:val="%1)"/></w:lvl>
      <w:lvl w:ilvl="1"><w:start w:val="27"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%1.%2)"/></w:lvl>
      </w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let paragraph = |level, text| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let body = [
        (0, "Parent"),
        (1, "First"),
        (1, "Second"),
        (0, "Next"),
        (1, "Reset"),
    ]
    .into_iter()
    .map(|(level, text)| paragraph(level, text))
    .collect::<String>();
    let bytes = docx(&body, &[("word/numbering.xml", &numbering)]);
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        result.markdown,
        "4. Parent\n\n   27. First\n   28. Second\n5. Next\n\n   27. Reset\n"
    );
    assert_eq!(
        pulldown_cmark::Parser::new(&result.markdown)
            .filter(|event| matches!(
                event,
                pulldown_cmark::Event::Start(pulldown_cmark::Tag::List(Some(27)))
            ))
            .count(),
        2
    );
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.code == "docx_list_simplified")
    );
}

#[test]
fn simplifies_list_numbers_that_exceed_markdown_limit() {
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0">
        <w:lvl w:ilvl="0"><w:start w:val="1000000000"/><w:numFmt w:val="decimal"/></w:lvl>
        </w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let body = r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Item</w:t></w:r></w:p>"#;
    let bytes = docx(body, &[("word/numbering.xml", &numbering)]);
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(result.markdown, "1. Item\n");
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.code == "docx_list_simplified")
    );
}

#[test]
fn keeps_nested_lists_and_restarts_with_simplified_numbering() {
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0">
      <w:lvl w:ilvl="0"><w:start w:val="3"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
      <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2."/></w:lvl>
      <w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2.%3."/></w:lvl>
      </w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let paragraph = |level, text| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let body = [
        (0, "Parent"),
        (1, "First"),
        (2, "Deep"),
        (1, "Second"),
        (0, "Next"),
        (1, "Reset"),
    ]
    .into_iter()
    .map(|(level, text)| paragraph(level, text))
    .collect::<String>();
    let bytes = docx(&body, &[("word/numbering.xml", &numbering)]);
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        result.markdown,
        "3. Parent\n   1. First\n      1. Deep\n   2. Second\n4. Next\n   1. Reset\n"
    );
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.code == "docx_list_simplified")
    );
}

#[test]
fn preserves_nested_lists_and_restarts_children() {
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}">
          <w:abstractNum w:abstractNumId="0">
            <w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl>
            <w:lvl w:ilvl="1"><w:start w:val="3"/><w:numFmt w:val="decimal"/></w:lvl>
          </w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
        </w:numbering>"#
    );
    let paragraph = |level, text| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let body = [(0, "First"), (1, "A"), (1, "B"), (0, "Second"), (1, "C")]
        .into_iter()
        .map(|(level, text)| paragraph(level, text))
        .collect::<String>();
    let bytes = docx(&body, &[("word/numbering.xml", &numbering)]);
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        result.markdown,
        "- First\n\n  3. A\n  4. B\n- Second\n\n  3. C\n"
    );
    assert_eq!(
        pulldown_cmark::Parser::new(&result.markdown)
            .filter(|event| matches!(
                event,
                pulldown_cmark::Event::Start(pulldown_cmark::Tag::List(Some(3)))
            ))
            .count(),
        2
    );
    assert!(result.report.warnings.is_empty());
}

#[test]
fn separates_adjacent_independent_numbered_lists() {
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0">
        <w:lvl w:ilvl="0"><w:start w:val="3"/><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
        <w:num w:numId="2"><w:abstractNumId w:val="0"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="7"/></w:lvlOverride></w:num>
        <w:num w:numId="3"><w:abstractNumId w:val="0"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num>
        </w:numbering>"#
    );
    let paragraph = |id, text| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:numId w:val="{id}"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let body = [(1, "First"), (2, "Second"), (2, "Third"), (3, "Fourth")]
        .into_iter()
        .map(|(id, text)| paragraph(id, text))
        .collect::<String>();
    let result = convert(
        docx(&body, &[("word/numbering.xml", &numbering)]).as_slice(),
        FileFormat::Docx,
        Ocr::default(),
    )
    .unwrap();
    assert_eq!(
        result.markdown,
        "3. First\n7) Second\n8) Third\n1. Fourth\n"
    );
    let starts: Vec<_> = pulldown_cmark::Parser::new(&result.markdown)
        .filter_map(|event| match event {
            pulldown_cmark::Event::Start(pulldown_cmark::Tag::List(Some(start))) => Some(start),
            _ => None,
        })
        .collect();
    assert_eq!(starts, [3, 7, 1]);
}

#[test]
fn separates_adjacent_independent_nested_lists() {
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0">
        <w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl>
        <w:lvl w:ilvl="1"><w:start w:val="3"/><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
        <w:num w:numId="2"><w:abstractNumId w:val="0"/><w:lvlOverride w:ilvl="1"><w:startOverride w:val="7"/></w:lvlOverride></w:num>
        </w:numbering>"#
    );
    let paragraph = |id, level, text| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{id}"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let body = [
        (1, 0, "Parent"),
        (1, 1, "First"),
        (2, 1, "Second"),
        (2, 1, "Third"),
        (1, 0, "Next"),
    ]
    .into_iter()
    .map(|(id, level, text)| paragraph(id, level, text))
    .collect::<String>();
    let result = convert(
        docx(&body, &[("word/numbering.xml", &numbering)]).as_slice(),
        FileFormat::Docx,
        Ocr::default(),
    )
    .unwrap();
    let starts: Vec<_> = pulldown_cmark::Parser::new(&result.markdown)
        .filter_map(|event| match event {
            pulldown_cmark::Event::Start(pulldown_cmark::Tag::List(Some(start))) => Some(start),
            _ => None,
        })
        .collect();
    assert_eq!(starts, [1, 3, 7], "{}", result.markdown);
}

#[test]
fn applies_word_numbering_start_override() {
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0">
          <w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl>
        </w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/>
          <w:lvlOverride w:ilvl="0"><w:startOverride w:val="5"/></w:lvlOverride>
        </w:num><w:num w:numId="2"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let bytes = docx(
        r#"<w:p><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Item</w:t></w:r></w:p>
        <w:p><w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Next</w:t></w:r></w:p>"#,
        &[("word/numbering.xml", &numbering)],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(result.markdown, "5. Item\n6. Next\n");
    assert!(result.report.warnings.is_empty());
}

#[test]
fn table_heading_style_keeps_bold_outside_tables() {
    let styles = format!(
        r#"<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:styleId="TableHeading"><w:rPr><w:b/></w:rPr></w:style></w:styles>"#
    );
    let bytes = docx(
        r#"<w:p><w:pPr><w:pStyle w:val="TableHeading"/></w:pPr><w:r><w:t>Caption</w:t></w:r></w:p>"#,
        &[("word/styles.xml", &styles)],
    );
    let result = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(result.markdown, "**Caption**\n");
}

#[test]
fn inherits_heading_and_numbering_properties_unless_overridden() {
    let styles = format!(
        r#"<w:styles xmlns:w="{W}">
          <w:style w:type="paragraph" w:styleId="BaseHeading">
            <w:name w:val="heading 1"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr>
          </w:style>
          <w:style w:type="paragraph" w:styleId="ChildHeading"><w:basedOn w:val="BaseHeading"/></w:style>
          <w:style w:type="paragraph" w:styleId="Title"><w:basedOn w:val="ChildHeading"/></w:style>
          <w:style w:type="paragraph" w:styleId="BaseList">
            <w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr>
          </w:style>
          <w:style w:type="paragraph" w:styleId="List"><w:basedOn w:val="BaseList"/></w:style>
        </w:styles>"#,
    );
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}">
          <w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
          <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
        </w:numbering>"#,
    );
    let bytes = docx(
        r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="Title"/><w:outlineLvl w:val="2"/></w:pPr><w:r><w:t>Lower</w:t></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="BaseHeading"/><w:outlineLvl w:val="9"/></w:pPr><w:r><w:t>Not a heading</w:t></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="List"/></w:pPr><w:r><w:t>Item</w:t></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="List"/><w:numPr><w:ilvl w:val="0"/></w:numPr></w:pPr><w:r><w:t>Same list</w:t></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="List"/><w:numPr><w:numId w:val="0"/></w:numPr></w:pPr><w:r><w:t>Not an item</w:t></w:r></w:p>"#,
        &[
            ("word/styles.xml", &styles),
            ("word/numbering.xml", &numbering),
        ],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        doc.markdown,
        "# Title\n\n### Lower\n\nNot a heading\n\n- Item\n- Same list\n\nNot an item\n"
    );
    assert!(doc.report.warnings.is_empty());
}

#[test]
fn keeps_a_literal_exclamation_before_a_link() {
    let bytes = docx(
        r#"<w:p><w:r><w:t>!</w:t></w:r><w:hyperlink r:id="rId1"><w:r><w:t>Manual</w:t></w:r></w:hyperlink></w:p>"#,
        &[(RELS, &links("https://example.invalid/manual"))],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        doc.markdown,
        "\\![Manual](https://example.invalid/manual)\n"
    );
}

#[test]
fn preserves_nonbreaking_hyphens() {
    let bytes = docx(
        "<w:p><w:r><w:t>Jean</w:t><w:noBreakHyphen/><w:t>Luc</w:t></w:r></w:p>",
        &[],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(doc.markdown, "Jean\u{2011}Luc\n");
}

#[test]
fn streams_each_png_once_and_keeps_its_document_positions() {
    let second = DRAWING.replace("rImage", "rAgain");
    let bytes = image_fixture(
        &format!(
            r#"<w:p><w:r><w:t>Before </w:t>{DRAWING}<w:t> after.</w:t></w:r></w:p><w:p><w:r>{second}</w:r></w:p>"#
        ),
        &format!(
            r#"<Relationship Id="rImage" Type="{R}/image" Target="media/plot.png"/>
            <Relationship Id="rAgain" Type="{R}/image" Target="/word/media/plot.png"/>"#
        ),
        Some(PNG),
    );
    let mut output = Vec::new();
    let mut saved = Vec::new();
    let report = convert_docx_to_with_images(
        bytes.as_slice(),
        Ocr::default(),
        &mut output,
        |name, image| {
            assert_eq!(name, "image-001.png");
            let mut data = Vec::new();
            io::copy(image, &mut data)?;
            saved.push(data);
            Ok("media/Plot (50%).png".into())
        },
    )
    .unwrap();
    assert_eq!(saved, [PNG]);
    assert_eq!(
        String::from_utf8(output).unwrap(),
        concat!(
            "Before ![Plot \\[1\\]](media/Plot%20\\(50%25\\).png) after.\n\n",
            "![Plot \\[1\\]](media/Plot%20\\(50%25\\).png)\n",
        )
    );
    assert_eq!(report.source_format, FileFormat::Docx);
    assert!(report.warnings.is_empty());
    let plain = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(plain.markdown, "Before  after.\n");
    assert!(plain.report.warnings.is_empty());
}

#[test]
fn keeps_exported_images_when_a_merged_table_needs_fallback() {
    let bytes = image_fixture(
        &format!(
            r#"<w:tbl><w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Before </w:t>{DRAWING}<w:t> after</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
        ),
        &format!(r#"<Relationship Id="rImage" Type="{R}/image" Target="media/plot.png"/>"#),
        Some(PNG),
    );
    let mut output = Vec::new();
    let report =
        convert_docx_to_with_images(bytes.as_slice(), Ocr::default(), &mut output, |_, image| {
            let mut saved = Vec::new();
            io::copy(image, &mut saved)?;
            assert_eq!(saved, PNG);
            Ok("images/plot.png".into())
        })
        .unwrap();
    let markdown = String::from_utf8(output).unwrap();
    assert!(markdown.contains("Before ![Plot \\[1\\]](images/plot.png) after"));
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == "docx_table_simplified")
    );
}

#[test]
fn missing_external_and_invalid_pngs_keep_alt_text_without_links() {
    let body = format!("<w:p><w:r>{DRAWING}</w:r></w:p>");
    for (target, mode, data) in [
        ("media/plot.png", "", None),
        ("media/plot.png", r#"TargetMode="External""#, Some(PNG)),
        ("media/../media/plot.png", "", Some(PNG)),
        ("media/plot.png", "", Some(b"This is not a PNG".as_slice())),
    ] {
        let bytes = image_fixture(
            &body,
            &format!(r#"<Relationship Id="rImage" Type="{R}/image" Target="{target}" {mode}/>"#),
            data,
        );
        let mut output = Vec::new();
        let report =
            convert_docx_to_with_images(bytes.as_slice(), Ocr::default(), &mut output, |_, _| {
                panic!("nothing to save")
            })
            .unwrap();
        assert_eq!(output, b"Plot \\[1\\]\n");
        let [warning] = report.warnings.as_slice() else {
            panic!("expected an image warning")
        };
        assert_eq!(warning.code, "docx_skipped_image");
    }
}

#[test]
fn rejects_failed_or_incomplete_image_saves_before_writing_markdown() {
    let bytes = image_fixture(
        &format!("<w:p><w:r>{DRAWING}</w:r></w:p>"),
        &format!(r#"<Relationship Id="rImage" Type="{R}/image" Target="media/plot.png"/>"#),
        Some(PNG),
    );
    for (mode, kind) in [
        (0, io::ErrorKind::StorageFull),
        (1, io::ErrorKind::InvalidInput),
        (2, io::ErrorKind::InvalidInput),
        (3, io::ErrorKind::InvalidData),
    ] {
        let mut output = b"existing".to_vec();
        let result = convert_docx_to_with_images(
            bytes.as_slice(),
            Ocr::default(),
            &mut output,
            |_name, reader| match mode {
                0 => Err(io::ErrorKind::StorageFull.into()),
                1 => Ok("media/not-written.png".into()),
                2 => {
                    io::copy(reader, &mut io::sink())?;
                    Ok("../outside.png".into())
                }
                _ => {
                    io::copy(reader, &mut io::sink())?;
                    Err(io::ErrorKind::InvalidData.into())
                }
            },
        );
        assert!(matches!(result, Err(ConversionError::Write(e)) if e.kind() == kind));
        assert_eq!(output, b"existing");
    }
}

#[test]
fn reports_a_corrupt_png_as_an_input_error() {
    let mut bytes = image_fixture(
        &format!("<w:p><w:r>{DRAWING}</w:r></w:p>"),
        &format!(r#"<Relationship Id="rImage" Type="{R}/image" Target="media/plot.png"/>"#),
        Some(PNG),
    );
    let start = ZipArchive::new(Cursor::new(&bytes))
        .unwrap()
        .by_name_raw(b"word/media/plot.png")
        .unwrap()
        .data_start()
        .unwrap() as usize;
    bytes[start + PNG.len() - 1] ^= 1;

    let mut output = b"existing".to_vec();
    let result = convert_docx_to_with_images(
        bytes.as_slice(),
        Ocr::default(),
        &mut output,
        |name, image| {
            io::copy(image, &mut io::sink())?;
            Ok(name.into())
        },
    );
    assert!(
        matches!(result, Err(ConversionError::InvalidDocument(ref reason)) if reason.contains("PNG")),
        "{result:?}"
    );
    assert_eq!(output, b"existing");
}

#[test]
fn keeps_word_formulas_in_place_and_inside_table_cells() {
    let bytes = docx(
        r#"<w:p><w:r><w:t>Start </w:t></w:r>
          <m:oMath><m:r><m:t>x</m:t></m:r></m:oMath>
          <m:oMath><m:r><m:t>y</m:t></m:r></m:oMath>
          <w:r><w:t> end.</w:t></w:r></w:p>
        <w:p><m:oMathPara><m:oMath><m:f>
          <m:num><m:r><m:t>a</m:t></m:r></m:num>
          <m:den><m:r><m:t>b</m:t></m:r></m:den>
        </m:f></m:oMath></m:oMathPara></w:p>
        <w:tbl>
          <w:tr><w:tc><w:p><w:r><w:t>Formula</w:t></w:r></w:p></w:tc></w:tr>
          <w:tr><w:tc><w:p><m:oMathPara><m:oMath><m:r><m:t>a|b</m:t></m:r></m:oMath></m:oMathPara></w:p></w:tc></w:tr>
        </w:tbl>
        <w:p><w:r><w:t>Tail.</w:t></w:r></w:p>"#,
        &[],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        doc.markdown,
        concat!(
            "Start $x$ $y$ end.\n\n",
            "$$\n\\frac{a}{b}\n$$\n\n",
            "| Formula |\n| --- |\n| $\\displaystyle \\text{a\\|b}$ |\n\nTail.\n",
        )
    );
    assert!(doc.report.warnings.is_empty());
}

#[test]
fn preserves_word_run_indices_and_literal_dollars() {
    let bytes = docx(
        r#"<w:p><w:r><w:t>A</w:t></w:r>
        <w:r><w:rPr><w:vertAlign w:val="subscript"/></w:rPr><w:t>i</w:t></w:r>
        <w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>2</w:t></w:r>
        <w:r><w:t> costs $5.</w:t></w:r></w:p>"#,
        &[],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(doc.markdown, "Ai2 costs \\$5.\n");
    assert!(
        doc.report
            .warnings
            .iter()
            .any(|w| w.code == "docx_inline_format_simplified")
    );
}

#[test]
fn preserves_direct_bold_and_italic_runs_with_explicit_off_values() {
    let bytes = docx(
        r#"<w:p><w:r><w:t>Before </w:t></w:r>
        <w:r><w:rPr><w:b/></w:rPr><w:t>a*</w:t></w:r>
        <w:r><w:rPr><w:i w:val="true"/></w:rPr><w:t>b</w:t></w:r>
        <w:r><w:rPr><w:b w:val="on"/><w:i w:val="1"/><w:vertAlign w:val="superscript"/></w:rPr><w:t>2</w:t></w:r>
        <w:r><w:rPr><w:b/><w:i/></w:rPr></w:r>
        <w:r><w:rPr><w:b w:val="0"/><w:i w:val="off"/></w:rPr><w:t> after.</w:t></w:r></w:p>"#,
        &[],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(doc.markdown, "Before a\\*b***2*** after.\n");
    assert!(
        doc.report
            .warnings
            .iter()
            .any(|w| w.code == "docx_inline_format_simplified")
    );
}

#[test]
fn inherits_emphasis_through_styles_and_applies_direct_overrides_last() {
    let styles = format!(
        r#"<w:styles xmlns:w="{W}">
        <w:docDefaults><w:rPrDefault><w:rPr><w:b/></w:rPr></w:rPrDefault></w:docDefaults>
        <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:rPr><w:i/></w:rPr></w:style>
        <w:style w:type="paragraph" w:styleId="Caption">
          <w:basedOn w:val="Normal"/><w:rPr><w:b/><w:i w:val="off"/></w:rPr>
        </w:style>
        <w:style w:type="character" w:default="1" w:styleId="DefaultRun"><w:rPr><w:b/></w:rPr></w:style>
        <w:style w:type="character" w:styleId="BaseRun"><w:rPr><w:b/></w:rPr></w:style>
        <w:style w:type="character" w:styleId="Term">
          <w:basedOn w:val="BaseRun"/><w:rPr><w:i/></w:rPr>
        </w:style>
    </w:styles>"#
    );
    let bytes = docx(
        r#"<w:p><w:r><w:t>Defaults</w:t></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="Caption"/></w:pPr>
          <w:r><w:t>Caption </w:t></w:r>
          <w:r><w:rPr><w:rStyle w:val="Term"/></w:rPr><w:t>term </w:t></w:r>
          <w:r><w:rPr><w:rStyle w:val="BaseRun"/></w:rPr><w:t>base </w:t></w:r>
          <w:r><w:rPr><w:b w:val="0"/><w:i w:val="false"/></w:rPr><w:t>plain</w:t></w:r>
        </w:p>
        <w:tbl><w:tr><w:tc><w:p><w:pPr><w:pStyle w:val="Caption"/></w:pPr>
          <w:hyperlink r:id="rId1"><w:r><w:rPr><w:rStyle w:val="Term"/></w:rPr><w:t>Link</w:t></w:r></w:hyperlink>
        </w:p></w:tc></w:tr></w:tbl>"#,
        &[
            ("word/styles.xml", &styles),
            (RELS, &links("https://example.invalid/docx")),
        ],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        doc.markdown,
        concat!(
            "*Defaults*\n\n",
            "***Caption*** **term** ***base*** plain\n\n",
            "| [**Link**](https://example.invalid/docx) |\n| --- |\n",
        )
    );
    assert!(doc.report.warnings.is_empty());
}

#[test]
fn ignores_cyclic_styles_and_still_applies_direct_emphasis() {
    let styles = format!(
        r#"<w:styles xmlns:w="{W}">
        <w:style w:type="paragraph" w:styleId="A"><w:basedOn w:val="B"/><w:rPr><w:i/></w:rPr></w:style>
        <w:style w:type="paragraph" w:styleId="B"><w:basedOn w:val="A"/><w:rPr><w:b/></w:rPr></w:style>
    </w:styles>"#
    );
    let bytes = docx(
        r#"<w:p><w:pPr><w:pStyle w:val="A"/></w:pPr><w:r><w:t>Plain</w:t></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="B"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Direct</w:t></w:r></w:p>"#,
        &[("word/styles.xml", &styles)],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(doc.markdown, "Plain\n\n**Direct**\n");
    let [warning] = doc.report.warnings.as_slice() else {
        panic!("expected one style warning")
    };
    assert_eq!(warning.code, "docx_style_cycle");
}

#[test]
fn marks_unsupported_formulas_without_exposing_their_text_in_warnings() {
    let bytes = docx(
        r#"<w:p><w:r><w:t>Before </w:t></w:r>
        <m:oMath><m:unknown><m:t>private</m:t></m:unknown></m:oMath>
        <w:r><w:t> after.</w:t></w:r></w:p>"#,
        &[],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(doc.markdown, "Before \\[Unsupported formula\\] after.\n");
    let [warning] = doc.report.warnings.as_slice() else {
        panic!("expected a warning")
    };
    assert_eq!(warning.code, "docx_math_unsupported");
    assert!(!warning.message.contains("private"));
}

#[test]
fn keeps_link_labels_and_reports_missing_or_unsupported_targets() {
    let body =
        r#"<w:p><w:hyperlink r:id="rId1"><w:r><w:t>Reference</w:t></w:r></w:hyperlink></w:p>"#;
    for bytes in [
        docx(body, &[]),
        docx(body, &[(RELS, &links("file:///private.docx"))]),
    ] {
        let document = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
        assert_eq!(document.markdown, "Reference\n");
        let [warning] = document.report.warnings.as_slice() else {
            panic!("expected one warning")
        };
        assert_eq!(warning.code, "docx_skipped_link");
        assert!(!warning.message.contains("private"));
    }
}

#[test]
fn rejects_broken_zip_and_xml_without_writing_partial_markdown() {
    let truncated =
        format!(r#"<w:document xmlns:w="{W}"><w:body><w:p><w:r><w:t>private</w:t></w:r></w:p>"#);
    for (bytes, part) in [
        (b"Not a ZIP file".to_vec(), "ZIP archive"),
        (zip(&[]), MAIN),
        (zip(&[(MAIN, "private")]), MAIN),
        (zip(&[(MAIN, &truncated)]), MAIN),
        (zip(&[(MAIN, "<unrelated/>")]), MAIN),
    ] {
        let mut output = b"existing output".to_vec();
        let error = convert_to(
            bytes.as_slice(),
            FileFormat::Docx,
            Ocr::default(),
            &mut output,
        )
        .unwrap_err();
        assert!(
            matches!(error, ConversionError::InvalidDocument(reason) if reason.contains(part) && !reason.contains("private"))
        );
        assert_eq!(output, b"existing output");
    }

    let empty = docx("<w:p/>", &[]);
    let document = convert(empty.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert!(document.markdown.is_empty() && document.report.warnings.is_empty());
}

#[test]
fn rejects_forced_ocr_before_reading_and_keeps_io_errors() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::ConnectionReset.into())
        }
    }
    let forced = Ocr {
        mode: OcrMode::Force,
        ..Ocr::default()
    };
    assert!(matches!(
        convert(Source::Reader(&mut Broken), FileFormat::Docx, forced),
        Err(ConversionError::UnsupportedOcrMode {
            format: FileFormat::Docx,
            mode: OcrMode::Force
        }),
    ));
    assert!(matches!(
        convert(Source::Reader(&mut Broken), FileFormat::Docx, Ocr::default()),
        Err(ConversionError::Read(e)) if e.kind() == io::ErrorKind::ConnectionReset,
    ));
    let dir = tempdir().unwrap();
    assert!(matches!(
        convert(dir.path().join("missing.docx"), FileFormat::Docx, Ocr::default()),
        Err(ConversionError::Read(e)) if e.kind() == io::ErrorKind::NotFound,
    ));
}

#[test]
fn rejects_an_oversized_xml_part() {
    let styles = " ".repeat((4 << 20) + 1);
    let bytes = docx("", &[("word/styles.xml", &styles)]);
    assert!(matches!(
        convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()),
        Err(ConversionError::InvalidDocument(reason)) if reason.contains("word/styles.xml") && reason.contains("4 MiB"),
    ));
}

#[test]
fn preserves_footnotes_in_first_reference_order() {
    let notes = format!(
        r#"<w:footnotes xmlns:w="{W}">
          <w:footnote w:type="separator" w:id="0"><w:p><w:r><w:t>Separator</w:t></w:r></w:p></w:footnote>
          <w:footnote w:type="continuationSeparator" w:id="1"><w:p><w:r><w:t>Continuation</w:t></w:r></w:p></w:footnote>
          <w:footnote w:id="3"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:tab/><w:t>Вторая сноска.</w:t></w:r></w:p></w:footnote>
          <w:footnote w:id="9"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:tab/><w:t>First note.</w:t></w:r></w:p></w:footnote>
          <w:footnote w:id="12"><w:p><w:r><w:t>Unreferenced</w:t></w:r></w:p></w:footnote>
        </w:footnotes>"#
    );
    let bytes = docx(
        r#"<w:p><w:r><w:t>First</w:t><w:footnoteReference w:id="9"/><w:t>.</w:t></w:r></w:p>
        <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Второй</w:t><w:footnoteReference w:id="3"/></w:r></w:p></w:tc></w:tr></w:tbl>
        <w:p><w:del><w:r><w:footnoteReference w:id="12"/></w:r></w:del><w:r><w:t>Again</w:t><w:footnoteReference w:id="9"/><w:t>.</w:t></w:r></w:p>"#,
        &[("word/footnotes.xml", &notes)],
    );
    let document = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    let expected = concat!(
        "First[^1].\n\n| Второй[^2] |\n| --- |\n\nAgain[^1].\n\n",
        "[^1]: First note.\n[^2]: Вторая сноска.\n",
    );
    assert_eq!(document.markdown, expected);
    assert!(document.report.warnings.is_empty());
    let mut references = Vec::new();
    let mut definitions = Vec::new();
    for event in pulldown_cmark::Parser::new_ext(
        &document.markdown,
        pulldown_cmark::Options::ENABLE_FOOTNOTES,
    ) {
        match event {
            pulldown_cmark::Event::FootnoteReference(label) => references.push(label.to_string()),
            pulldown_cmark::Event::Start(pulldown_cmark::Tag::FootnoteDefinition(label)) => {
                definitions.push(label.to_string());
            }
            _ => {}
        }
    }
    assert_eq!(references, ["1", "2", "1"]);
    assert_eq!(definitions, ["1", "2"]);
    let mut output = Vec::new();
    let report = convert_to(
        bytes.as_slice(),
        FileFormat::Docx,
        Ocr::default(),
        &mut output,
    )
    .unwrap();
    assert_eq!(output, expected.as_bytes());
    assert!(report.warnings.is_empty());
}

#[test]
fn keeps_footnote_paragraphs_and_their_own_hyperlink_targets() {
    let notes = format!(
        r#"<w:footnotes xmlns:w="{W}" xmlns:r="{R}"><w:footnote w:id="4">
          <w:p><w:r><w:footnoteRef/></w:r><w:r><w:tab/><w:t>Note </w:t></w:r>
            <w:hyperlink r:id="rId1"><w:r><w:rPr><w:b/></w:rPr><w:t>source</w:t></w:r></w:hyperlink></w:p>
          <w:p><w:r><w:t>Second paragraph.</w:t><w:br/><w:t>Next line.</w:t></w:r></w:p>
        </w:footnote></w:footnotes>"#
    );
    let bytes = docx(
        r#"<w:p><w:hyperlink r:id="rId1"><w:r><w:t>Main</w:t></w:r></w:hyperlink><w:r><w:footnoteReference w:id="4"/></w:r></w:p>"#,
        &[
            ("word/footnotes.xml", &notes),
            (RELS, &links("https://example.invalid/main")),
            (
                "word/_rels/footnotes.xml.rels",
                &links("https://example.invalid/note"),
            ),
        ],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        doc.markdown,
        concat!(
            "[Main](https://example.invalid/main)[^1]\n\n",
            "[^1]: Note [**source**](https://example.invalid/note)\n    \n    Second paragraph.  \n    Next line.\n"
        )
    );
    assert!(doc.report.warnings.is_empty());
}

#[test]
fn warns_about_unavailable_footnotes_without_dangling_markdown_references() {
    let body =
        r#"<w:p><w:r><w:t>Keep text</w:t><w:footnoteReference w:id="8"/><w:t>.</w:t></w:r></w:p>"#;
    for notes in [
        None,
        Some(format!(
            r#"<w:footnotes xmlns:w="{W}"><w:footnote w:type="separator" w:id="8"><w:p/></w:footnote></w:footnotes>"#
        )),
    ] {
        let parts: Vec<_> = notes
            .as_deref()
            .map(|n| ("word/footnotes.xml", n))
            .into_iter()
            .collect();
        let bytes = docx(body, &parts);
        let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
        assert_eq!(doc.markdown, "Keep text\\[Footnote unavailable\\].\n");
        assert!(
            doc.report
                .warnings
                .iter()
                .any(|w| w.code == "docx_missing_footnote")
        );
    }
}

#[test]
fn rejects_invalid_footnote_parts_without_exposing_note_text() {
    for (notes, expected) in [
        ("<private", "word/footnotes.xml"),
        ("<unrelated/>", "word/footnotes.xml"),
        (
            &format!(
                r#"<w:footnotes xmlns:w="{W}"><w:footnote w:id="2"><w:p/></w:footnote><w:footnote w:id="2"><w:p><w:r><w:t>private</w:t></w:r></w:p></w:footnote></w:footnotes>"#
            ),
            "Duplicate DOCX footnote id",
        ),
    ] {
        let bytes = docx("", &[("word/footnotes.xml", notes)]);
        let mut output = b"existing".to_vec();
        let err = convert_to(
            bytes.as_slice(),
            FileFormat::Docx,
            Ocr::default(),
            &mut output,
        )
        .unwrap_err();
        assert!(
            matches!(err, ConversionError::InvalidDocument(ref s) if s.contains(expected) && !s.contains("private"))
        );
        assert_eq!(output, b"existing");
    }
}

#[test]
fn rejects_oversized_footnotes_before_parsing() {
    let notes = " ".repeat((32 << 20) + 1);
    let bytes = docx("", &[("word/footnotes.xml", &notes)]);
    let error = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap_err();
    assert!(
        matches!(error, ConversionError::InvalidDocument(ref s) if s.contains("word/footnotes.xml") && s.contains("32 MiB"))
    );
}

#[test]
fn skips_only_the_tab_after_a_visible_footnote_marker() {
    let notes = format!(
        r#"<w:footnotes xmlns:w="{W}"><w:footnote w:id="2">
          <w:p><w:r><w:rPr><w:b/></w:rPr><w:footnoteRef/><w:tab/><w:t>Bold note.</w:t></w:r></w:p>
          <w:p><w:r><w:tab/><w:t>Indented paragraph.</w:t></w:r></w:p>
        </w:footnote></w:footnotes>"#
    );
    let bytes = docx(
        r#"<w:p><w:r><w:t>Body</w:t><w:footnoteReference w:id="2"/></w:r></w:p>"#,
        &[("word/footnotes.xml", &notes)],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(
        doc.markdown,
        "Body[^1]\n\n[^1]: **Bold note.**\n    \n    &#9;Indented paragraph.\n"
    );
    assert!(doc.report.warnings.is_empty());
}

#[test]
fn matches_equivalent_decimal_footnote_ids() {
    for (definition, reference) in [
        ("2", "02"),
        ("2", "+2"),
        ("  +0002  ", "2"),
        ("-02", "-2"),
        ("-0", "+000"),
        ("+0009223372036854775808123", "9223372036854775808123"),
    ] {
        let notes = format!(
            r#"<w:footnotes xmlns:w="{W}"><w:footnote w:id="{definition}"><w:p><w:r><w:t>Note</w:t></w:r></w:p></w:footnote></w:footnotes>"#
        );
        let body = format!(
            r#"<w:p><w:r><w:t>Body</w:t><w:footnoteReference w:id="{reference}"/></w:r></w:p>"#
        );
        let bytes = docx(&body, &[("word/footnotes.xml", &notes)]);
        let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
        assert_eq!(
            doc.markdown, "Body[^1]\n\n[^1]: Note\n",
            "definition={definition}, reference={reference}"
        );
        assert!(doc.report.warnings.is_empty());
    }
}

#[test]
fn reuses_numbers_for_equivalent_decimal_footnote_ids() {
    let notes = format!(
        r#"<w:footnotes xmlns:w="{W}"><w:footnote w:id="02"><w:p><w:r><w:t>Note</w:t></w:r></w:p></w:footnote></w:footnotes>"#
    );
    let bytes = docx(
        r#"<w:p><w:r><w:t>Body</w:t><w:footnoteReference w:id="2"/><w:footnoteReference w:id="+2"/><w:footnoteReference w:id="0002"/></w:r></w:p>"#,
        &[("word/footnotes.xml", &notes)],
    );
    let doc = convert(bytes.as_slice(), FileFormat::Docx, Ocr::default()).unwrap();
    assert_eq!(doc.markdown, "Body[^1][^1][^1]\n\n[^1]: Note\n");
    assert!(doc.report.warnings.is_empty());
}

#[test]
fn rejects_duplicate_decimal_footnote_ids_without_partial_output() {
    for (first, second) in [("2", "02"), ("+2", "2"), ("-02", "-2"), ("-0", "+00")] {
        let notes = format!(
            r#"<w:footnotes xmlns:w="{W}"><w:footnote w:id="{first}"><w:p/></w:footnote><w:footnote w:id="{second}"><w:p/></w:footnote></w:footnotes>"#
        );
        let bytes = docx("", &[("word/footnotes.xml", &notes)]);
        let mut output = b"existing output".to_vec();
        let err = convert_to(
            bytes.as_slice(),
            FileFormat::Docx,
            Ocr::default(),
            &mut output,
        )
        .unwrap_err();
        assert!(
            matches!(err,ConversionError::InvalidDocument(ref s) if s.contains("Duplicate DOCX footnote id"))
        );
        assert_eq!(output, b"existing output");
    }
}
