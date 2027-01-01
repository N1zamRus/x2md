use crate::{
    ConversionError, ConversionReport, ConversionWarning, FileFormat, MarkdownDocument, Ocr, Source,
};
use std::{io::Write, path::PathBuf, process::Command};

/// Settings for the optional, separately installed Pandoc executable.
#[derive(Clone, Debug)]
pub struct PandocOptions {
    pub executable: PathBuf,
    pub data_dir: Option<PathBuf>,
    /// Directory in which Pandoc should extract embedded media.
    pub media_dir: Option<PathBuf>,
}

impl Default for PandocOptions {
    fn default() -> Self {
        Self {
            executable: PathBuf::from("pandoc"),
            data_dir: None,
            media_dir: None,
        }
    }
}

/// Select the DOCX converter without changing the existing conversion APIs.
#[derive(Clone, Debug, Default)]
pub enum DocxBackend {
    #[default]
    Native,
    Pandoc(PandocOptions),
}

/// Convert a DOCX document using the selected backend.
pub fn convert_docx_with_backend<'a>(
    source: impl Into<Source<'a>>,
    ocr: Ocr<'a>,
    backend: &DocxBackend,
) -> Result<MarkdownDocument, ConversionError> {
    let options = match backend {
        DocxBackend::Native => return crate::convert(source, FileFormat::Docx, ocr),
        DocxBackend::Pandoc(options) => options,
    };
    ocr.mode.reject_forced(FileFormat::Docx)?;
    let input = crate::input::InputFile::open(source.into(), "DOCX")?;
    let mut filter = tempfile::Builder::new()
        .suffix(".lua")
        .tempfile()
        .map_err(|e| crate::error::temporary_error("DOCX", e))?;
    filter
        .write_all(include_bytes!("docx/checkbox-paragraphs.lua"))
        .map_err(|e| crate::error::temporary_error("DOCX", e))?;
    filter
        .flush()
        .map_err(|e| crate::error::temporary_error("DOCX", e))?;
    let mut command = Command::new(&options.executable);
    if let Some(data_dir) = &options.data_dir {
        command.arg("--data-dir").arg(data_dir);
    }
    command
        .args(["--from", "docx", "--to", "gfm-raw_html", "--lua-filter"])
        .arg(filter.path());
    if let Some(media_dir) = &options.media_dir {
        command.arg("--extract-media").arg(media_dir);
    }
    let output = command.arg(input.path()).output().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            ConversionError::BackendUnavailable(format!(
                "Pandoc executable not found: {}",
                options.executable.display()
            ))
        } else {
            ConversionError::BackendFailed(format!("Could not start Pandoc: {error}"))
        }
    })?;
    let diagnostic = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if !output.status.success() {
        return Err(ConversionError::BackendFailed(format!(
            "Pandoc exited with {}: {diagnostic}",
            output.status
        )));
    }
    let markdown = String::from_utf8(output.stdout).map_err(|error| {
        ConversionError::BackendFailed(format!("Pandoc returned invalid UTF-8: {error}"))
    })?;
    let has_html =
        pulldown_cmark::Parser::new_ext(&markdown, pulldown_cmark::Options::all()).any(|event| {
            matches!(
                event,
                pulldown_cmark::Event::Html(_) | pulldown_cmark::Event::InlineHtml(_)
            )
        });
    if has_html || markdown.lines().any(|line| line.trim() == "[TABLE]") {
        return Err(ConversionError::BackendFailed(
            "Pandoc could not represent the document safely without HTML; use the native DOCX converter.".into(),
        ));
    }
    let mut warnings = Vec::new();
    if !diagnostic.is_empty() {
        warnings.push(ConversionWarning {
            code: "pandoc_diagnostic",
            message: diagnostic,
            page: None,
        });
    }
    if options.media_dir.is_none() && markdown.contains("![") {
        warnings.push(ConversionWarning {
            code: "pandoc_media_not_extracted",
            message:
                "Pandoc returned image links without extracting media; set media_dir to save it."
                    .into(),
            page: None,
        });
    }
    Ok(MarkdownDocument {
        markdown,
        report: ConversionReport {
            source_format: FileFormat::Docx,
            backends: vec!["pandoc"],
            warnings,
        },
    })
}
