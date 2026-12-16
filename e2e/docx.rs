//! DOCX end-to-end cases.

use crate::support::assert_golden;
use x2md::FileFormat;

macro_rules! docx_case {
    ($name:ident, $path:literal) => {
        #[test]
        fn $name() {
            assert_golden($path, FileFormat::Docx);
        }
    };
}

docx_case!(caltech, "docx/caltech/input.docx");
docx_case!(cape, "docx/cape/input.docx");
docx_case!(colorado, "docx/colorado/input.docx");
docx_case!(feedback, "docx/feedback/input.docx");
docx_case!(indiana, "docx/indiana/input.docx");
docx_case!(math, "docx/math/input.docx");
docx_case!(ontario, "docx/ontario/input.docx");
docx_case!(workbook, "docx/workbook/input.docx");
docx_case!(wsu, "docx/wsu/input.docx");
docx_case!(formatted_report, "docx/formatted-report/input.docx");
docx_case!(method_digital, "docx/method-digital/input.docx");
docx_case!(method_reading, "docx/method-reading/input.docx");
docx_case!(method_plants, "docx/method-plants/input.docx");
docx_case!(method_sorting, "docx/method-sorting/input.docx");
docx_case!(russian_english, "docx/russian-english/input.docx");
