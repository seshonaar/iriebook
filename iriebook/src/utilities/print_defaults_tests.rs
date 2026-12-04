use super::*;
use crate::engines::print_cover::resolve_spine_width;
use crate::utilities::print_cover::SpineWidth;

#[test]
fn draft2digital_uses_its_own_bleed_and_trim() {
    let setup = for_profile(PdfPageProfile::Draft2Digital, Some(428));

    assert_eq!(setup.printer, "Draft2Digital");
    assert_eq!(setup.trim_mm.width_mm, 139.7);
    assert_eq!(setup.trim_mm.height_mm, 215.9);
    assert_eq!(setup.bleed_mm, Bleed::all(3.175));
    assert_eq!(setup.interior_paper, "70g normal");
    assert_eq!(setup.cover_stock, "300g matte");
    assert_eq!(setup.cover_finish, "Matte");
    assert_eq!(setup.fold_safety_mm, 5.0);
    assert_eq!(setup.minimum_spine_lettering_mm, 6.0);
}

#[test]
fn bookbite_uses_the_european_three_millimetre_bleed() {
    let setup = for_profile(PdfPageProfile::Bookbite, Some(409));

    assert_eq!(setup.printer, "Bookbite");
    assert_eq!(setup.trim_mm.width_mm, 148.0);
    assert_eq!(setup.trim_mm.height_mm, 210.0);
    assert_eq!(setup.bleed_mm, Bleed::all(3.0));
}

#[test]
fn the_generated_page_count_drives_a_leaf_caliper_spine() {
    let setup = for_profile(PdfPageProfile::Bookbite, Some(320));

    assert_eq!(
        setup.spine,
        SpineWidth::LeafCaliper {
            page_count: 320,
            leaf_caliper_mm: 0.1,
            allowance_mm: 0.5,
        }
    );
    assert_eq!(resolve_spine_width(&setup.spine).unwrap(), 16.5);
}

#[test]
fn without_a_pdf_the_spine_waits_for_an_operator_page_count() {
    let setup = for_profile(PdfPageProfile::Bookbite, None);

    assert_eq!(
        setup.spine,
        SpineWidth::LeafCaliper {
            page_count: 1,
            leaf_caliper_mm: 0.1,
            allowance_mm: 0.5,
        }
    );
}
