//! PDF end-to-end cases.

use crate::support::assert_golden;
use x2md::FileFormat;

macro_rules! pdf_case {
    ($name:ident, $path:literal) => {
        #[test]
        fn $name() {
            assert_golden($path, FileFormat::Pdf);
        }
    };
}

pdf_case!(formatted_report, "pdf/formatted-report/input.pdf");
pdf_case!(annotation, "pdf/annotation/input.pdf");
pdf_case!(biology_edna, "pdf/biology-edna/input.pdf");
pdf_case!(climate_reading, "pdf/climate-reading/input.pdf");
pdf_case!(food_security, "pdf/food-security/input.pdf");
pdf_case!(food_systems, "pdf/food-systems/input.pdf");
pdf_case!(groundwater, "pdf/groundwater/input.pdf");
pdf_case!(lead_health, "pdf/lead-health/input.pdf");
pdf_case!(physics_forces, "pdf/physics-forces/input.pdf");
pdf_case!(programming_csharp, "pdf/programming-csharp/input.pdf");
pdf_case!(strain, "pdf/strain/input.pdf");
pdf_case!(topography, "pdf/topography/input.pdf");
pdf_case!(yellowstone, "pdf/yellowstone/input.pdf");
pdf_case!(russian_columns, "pdf/russian-columns/input.pdf");
pdf_case!(russian_forms, "pdf/russian-forms/input.pdf");
pdf_case!(russian_layout, "pdf/russian-layout/input.pdf");
pdf_case!(russian_mixed_hybrid, "pdf/russian-mixed-hybrid/input.pdf");
pdf_case!(russian_english, "pdf/russian-english/input.pdf");
