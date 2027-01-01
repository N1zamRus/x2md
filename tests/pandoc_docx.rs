#![cfg(not(target_arch = "wasm32"))]

use std::{io::Cursor, path::PathBuf};
use x2md::{ConversionError, DocxBackend, Ocr, PandocOptions, convert_docx_with_backend};

fn fixture(case: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("e2e/fixtures/docx")
        .join(case)
        .join("input.docx")
}

#[test]
fn missing_pandoc_is_reported() {
    let options = PandocOptions {
        executable: PathBuf::from("/nonexistent/x2md-pandoc"),
        ..Default::default()
    };
    let error = convert_docx_with_backend(
        fixture("footnotes"),
        Ocr::default(),
        &DocxBackend::Pandoc(options),
    )
    .unwrap_err();
    assert!(matches!(error, ConversionError::BackendUnavailable(_)));
}

#[test]
#[ignore = "requires an installed Pandoc; set X2MD_PANDOC_CLI and optionally X2MD_PANDOC_DATA_DIR"]
fn pandoc_preserves_project_docx_structure() {
    let options = PandocOptions {
        executable: std::env::var_os("X2MD_PANDOC_CLI")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("pandoc")),
        data_dir: std::env::var_os("X2MD_PANDOC_DATA_DIR").map(PathBuf::from),
        ..Default::default()
    };
    let backend = DocxBackend::Pandoc(options);
    let convert = |name| {
        convert_docx_with_backend(fixture(name), Ocr::default(), &backend)
            .unwrap()
            .markdown
    };
    let checklist = convert("multilingual-report");
    for item in [
        "- [x] Review the report",
        "- [x] Verify the totals",
        "- [ ] Approve the release",
    ] {
        assert!(checklist.contains(item), "{item}");
    }
    let cells =
        convert_docx_with_backend(fixture("merged-cells"), Ocr::default(), &backend).unwrap_err();
    assert!(
        matches!(cells, ConversionError::BackendFailed(ref message) if message.contains("without HTML"))
    );
    let lists = convert("nested-lists");
    for text in [
        "  - Collect data",
        "  - Review results",
        "  1.  Approve",
        "  2.  Publish",
    ] {
        assert!(lists.contains(text), "{text}");
    }
    let notes = convert("footnotes");
    for text in [
        "footnote[^1]",
        "примечание[^2]",
        "[^1]: This is the footnote text.",
        "[^2]: Источник данных",
    ] {
        assert!(notes.contains(text), "{text}");
    }
    let formulas = convert("formulas");
    for text in [r"\frac{1}{2}", r"\sqrt", r"\frac{3}{4}"] {
        assert!(formulas.contains(text), "{text}");
    }
    for markdown in [&checklist, &lists, &notes, &formulas] {
        assert!(
            !pulldown_cmark::Parser::new_ext(markdown, pulldown_cmark::Options::all()).any(
                |event| matches!(
                    event,
                    pulldown_cmark::Event::Html(_) | pulldown_cmark::Event::InlineHtml(_)
                )
            )
        );
    }
    let bytes = std::fs::read(fixture("footnotes")).unwrap();
    let mut reader = Cursor::new(bytes.clone());
    let from_bytes = convert_docx_with_backend(bytes.as_slice(), Ocr::default(), &backend).unwrap();
    let from_reader =
        convert_docx_with_backend(x2md::Source::Reader(&mut reader), Ocr::default(), &backend)
            .unwrap();
    assert_eq!(notes, from_bytes.markdown);
    assert_eq!(notes, from_reader.markdown);
}
