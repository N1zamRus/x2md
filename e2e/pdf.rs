//! PDF end-to-end cases.

use crate::support::assert_golden;
use x2md::FileFormat;

#[test]
fn formatted_report() {
    assert_golden("pdf/formatted-report/input.pdf", FileFormat::Pdf);
}

#[test]
fn annotation() {
    assert_golden("pdf/annotation/input.pdf", FileFormat::Pdf);
}

#[test]
fn biology_edna() {
    assert_golden("pdf/biology-edna/input.pdf", FileFormat::Pdf);
}

#[test]
fn climate_reading() {
    assert_golden("pdf/climate-reading/input.pdf", FileFormat::Pdf);
}

#[test]
fn food_security() {
    assert_golden("pdf/food-security/input.pdf", FileFormat::Pdf);
}

#[test]
fn food_systems() {
    assert_golden("pdf/food-systems/input.pdf", FileFormat::Pdf);
}

#[test]
fn groundwater() {
    assert_golden("pdf/groundwater/input.pdf", FileFormat::Pdf);
}

#[test]
fn lead_health() {
    assert_golden("pdf/lead-health/input.pdf", FileFormat::Pdf);
}

#[test]
fn physics_forces() {
    assert_golden("pdf/physics-forces/input.pdf", FileFormat::Pdf);
}

#[test]
fn programming_csharp() {
    assert_golden("pdf/programming-csharp/input.pdf", FileFormat::Pdf);
}

#[test]
fn strain() {
    assert_golden("pdf/strain/input.pdf", FileFormat::Pdf);
}

#[test]
fn topography() {
    assert_golden("pdf/topography/input.pdf", FileFormat::Pdf);
}

#[test]
fn yellowstone() {
    assert_golden("pdf/yellowstone/input.pdf", FileFormat::Pdf);
}

#[test]
fn russian_columns() {
    assert_golden("pdf/russian-columns/input.pdf", FileFormat::Pdf);
}

#[test]
fn russian_forms() {
    assert_golden("pdf/russian-forms/input.pdf", FileFormat::Pdf);
}

#[test]
fn russian_layout() {
    assert_golden("pdf/russian-layout/input.pdf", FileFormat::Pdf);
}

#[test]
fn russian_mixed_hybrid() {
    assert_golden("pdf/russian-mixed-hybrid/input.pdf", FileFormat::Pdf);
}

#[test]
fn russian_english() {
    assert_golden("pdf/russian-english/input.pdf", FileFormat::Pdf);
}
