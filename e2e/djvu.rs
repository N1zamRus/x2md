//! DjVu end-to-end cases.

use crate::support::assert_golden;
use x2md::FileFormat;

macro_rules! djvu_case {
    ($name:ident, $path:literal) => {
        #[test]
        fn $name() {
            assert_golden($path, FileFormat::Djvu);
        }
    };
}

djvu_case!(formatted_report, "djvu/formatted-report/input.djvu");
djvu_case!(annotation, "djvu/annotation/input.djvu");
djvu_case!(biology_edna, "djvu/biology-edna/input.djvu");
djvu_case!(climate_reading, "djvu/climate-reading/input.djvu");
djvu_case!(food_security, "djvu/food-security/input.djvu");
djvu_case!(food_systems, "djvu/food-systems/input.djvu");
djvu_case!(groundwater, "djvu/groundwater/input.djvu");
djvu_case!(lead_health, "djvu/lead-health/input.djvu");
djvu_case!(physics_forces, "djvu/physics-forces/input.djvu");
djvu_case!(programming_csharp, "djvu/programming-csharp/input.djvu");
djvu_case!(strain, "djvu/strain/input.djvu");
djvu_case!(topography, "djvu/topography/input.djvu");
djvu_case!(yellowstone, "djvu/yellowstone/input.djvu");
djvu_case!(russian_columns, "djvu/russian-columns/input.djvu");
djvu_case!(russian_forms, "djvu/russian-forms/input.djvu");
djvu_case!(russian_layout, "djvu/russian-layout/input.djvu");
djvu_case!(russian_mixed_hybrid, "djvu/russian-mixed-hybrid/input.djvu");
djvu_case!(russian_english, "djvu/russian-english/input.djvu");
