//! DjVu end-to-end cases.

use crate::support::assert_golden;
use x2md::FileFormat;

#[test]
fn formatted_report() {
    assert_golden("djvu/formatted-report/input.djvu", FileFormat::Djvu);
}

#[test]
fn annotation() {
    assert_golden("djvu/annotation/input.djvu", FileFormat::Djvu);
}

#[test]
fn biology_edna() {
    assert_golden("djvu/biology-edna/input.djvu", FileFormat::Djvu);
}

#[test]
fn climate_reading() {
    assert_golden("djvu/climate-reading/input.djvu", FileFormat::Djvu);
}

#[test]
fn food_security() {
    assert_golden("djvu/food-security/input.djvu", FileFormat::Djvu);
}

#[test]
fn food_systems() {
    assert_golden("djvu/food-systems/input.djvu", FileFormat::Djvu);
}

#[test]
fn groundwater() {
    assert_golden("djvu/groundwater/input.djvu", FileFormat::Djvu);
}

#[test]
fn lead_health() {
    assert_golden("djvu/lead-health/input.djvu", FileFormat::Djvu);
}

#[test]
fn physics_forces() {
    assert_golden("djvu/physics-forces/input.djvu", FileFormat::Djvu);
}

#[test]
fn programming_csharp() {
    assert_golden("djvu/programming-csharp/input.djvu", FileFormat::Djvu);
}

#[test]
fn strain() {
    assert_golden("djvu/strain/input.djvu", FileFormat::Djvu);
}

#[test]
fn topography() {
    assert_golden("djvu/topography/input.djvu", FileFormat::Djvu);
}

#[test]
fn yellowstone() {
    assert_golden("djvu/yellowstone/input.djvu", FileFormat::Djvu);
}

#[test]
fn russian_columns() {
    assert_golden("djvu/russian-columns/input.djvu", FileFormat::Djvu);
}

#[test]
fn russian_forms() {
    assert_golden("djvu/russian-forms/input.djvu", FileFormat::Djvu);
}

#[test]
fn russian_layout() {
    assert_golden("djvu/russian-layout/input.djvu", FileFormat::Djvu);
}

#[test]
fn russian_mixed_hybrid() {
    assert_golden("djvu/russian-mixed-hybrid/input.djvu", FileFormat::Djvu);
}

#[test]
fn russian_english() {
    assert_golden("djvu/russian-english/input.djvu", FileFormat::Djvu);
}
