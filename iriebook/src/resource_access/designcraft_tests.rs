use super::*;
use crate::engines::print_cover::{
    calculate_paperback_wrap, check_spine_frames, read_template_baseline, spine_frames_from_facts,
    wrap_transform_plan,
};
use crate::utilities::cover_metadata::CoverMergeFields;
use crate::utilities::cover_template::panel_role_from_name;
use crate::utilities::cover_template::{
    FRONT_ARTWORK_FIELD, TemplatePlaceholderAnchor, TemplatePlaceholderFact,
    TemplatePlaceholderRole, WRAP_ARTWORK_FIELD,
};
use crate::utilities::print_cover::{
    Bleed, PanelRole, PaperTrim, PaperbackBinding, PaperbackWrapSpec, SpineWidth,
};
use serde_json::json;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use tempfile::TempDir;
use zip::write::FileOptions;

fn write_template(path: &Path, mimetype: &str, meta: Value, document: Value) {
    let file = File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let stored = FileOptions::<()>::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(mimetype.as_bytes()).unwrap();
    let deflated =
        FileOptions::<()>::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("meta.json", deflated).unwrap();
    zip.write_all(serde_json::to_string(&meta).unwrap().as_bytes())
        .unwrap();
    zip.start_file("document.json", deflated).unwrap();
    zip.write_all(serde_json::to_string(&document).unwrap().as_bytes())
        .unwrap();
    zip.finish().unwrap();
}

fn valid_template(directory: &TempDir) -> PathBuf {
    let path = directory.path().join("wrap.designcraft");
    write_template(
        &path,
        DESIGNCRAFT_MIMETYPE,
        json!({"format":"designcraft","generator":"DesignCraft test","version":2}),
        json!({"settings":{"facingPages":false},"spreads":[]}),
    );
    path
}

fn template_with_blurb_placeholder(directory: &TempDir) -> PathBuf {
    let path = directory.path().join("rich.designcraft");
    write_template(
        &path,
        DESIGNCRAFT_MIMETYPE,
        json!({"format":"designcraft","generator":"DesignCraft test","version":2}),
        json!({
            "settings": {"facingPages": false},
            "spreads": [],
            "dataMerge": {"placeholders": [{
                "field": "Blurb",
                "role": "text",
                "anchor": {"kind": "text", "story": 12, "start": 0, "end": 9}
            }]}
        }),
    );
    path
}

#[allow(clippy::too_many_arguments)]
fn inspection_results(
    page_count: u32,
    facing_pages: bool,
    fold_guides: Value,
    items: Value,
    fields: Value,
    fonts: Value,
    links: Value,
) -> Value {
    json!([
        {
            "pageCount": page_count,
            "settings": {"facingPages": facing_pages, "pageWidth": 900.0, "pageHeight": 648.0},
            "spreads": [{"items": items}]
        },
        fold_guides,
        fields,
        fonts,
        links
    ])
}

fn default_items() -> Value {
    json!([
        {"name":"back","kind":"<group>","bounds":[0.0,0.0,432.0,648.0],"items":[
            {"name":"Back Blurb","kind":"<text frame>","bounds":[45.0,87.0,387.0,565.0]}
        ]},
        {"name":"front","kind":"<group>","bounds":[468.0,0.0,900.0,648.0],"items":[
            {"name":"Front Title","kind":"<text frame>","bounds":[488.0,472.0,880.0,570.0]}
        ]},
        {"name":"spine","kind":"<group>","bounds":[432.0,0.0,468.0,648.0],"items":[
            {"name":"Spine Title","kind":"<text frame>","bounds":[435.0,89.0,465.0,493.0]}
        ]},
        {"name":"background","kind":"<rectangle>","bounds":[-9.0,-9.0,909.0,657.0]}
    ])
}

fn default_fields() -> Value {
    json!([
        {"kind":"text","name":"Title","uses":2},
        {"kind":"text","name":"Series","uses":1},
        {"kind":"text","name":"Volume","uses":1},
        {"kind":"text","name":"Author","uses":2},
        {"kind":"text","name":"Blurb","uses":1}
    ])
}

#[cfg(unix)]
fn fake_cli(directory: &TempDir, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = directory.path().join("fake-designcraft");
    std::fs::write(&path, body).unwrap();
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&path, permissions).unwrap();
    path
}

#[cfg(unix)]
fn cli_script(results: &Value) -> String {
    format!(
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  echo 'designcraft-cli 0.22.0'\n  exit 0\nfi\ncat <<'JSON'\n{}\nJSON\n",
        serde_json::to_string(results).unwrap()
    )
}

#[cfg(unix)]
#[test]
fn reads_document_guides_fields_and_clean_resources() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let results = inspection_results(
        1,
        false,
        json!([
            {"orientation":"vertical","position":432.0},
            {"orientation":"vertical","position":468.0}
        ]),
        default_items(),
        default_fields(),
        json!([]),
        json!([]),
    );
    let cli = DesignCraftCli::new(fake_cli(&directory, &cli_script(&results)));

    let inspection = cli.inspect_template(&template).unwrap();
    assert_eq!(
        inspection.version,
        DesignCraftVersion {
            major: 0,
            minor: 22,
            patch: 0
        }
    );
    assert_eq!(inspection.page_count, 1);
    assert!(!inspection.facing_pages);
    assert_eq!(inspection.fold_guides_x_pt, vec![432.0, 468.0]);
    assert!(inspection.blocking_issues().is_empty());
    assert_eq!(inspection.fields.len(), 5);
    let spine_items = inspection.panels_in_role(PanelRole::Spine);
    assert!(spine_items.iter().any(|item| item.name == "Spine Title"));

    let baseline = read_template_baseline(
        PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        inspection.page_width_pt,
        inspection.page_height_pt,
        &inspection.fold_guides_x_pt,
    )
    .unwrap();
    assert!((baseline.spine_width_mm - 12.7).abs() < 1e-9);
}

#[cfg(unix)]
#[test]
fn inspection_reads_grouped_children_for_spine_roles() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let results = inspection_results(
        1,
        false,
        json!([
            {"orientation":"vertical","position":432.0},
            {"orientation":"vertical","position":468.0}
        ]),
        json!([
            {"name":"back","kind":"<group>","bounds":[0.0,0.0,432.0,648.0],"children":[]},
            {"name":"front","kind":"<group>","bounds":[468.0,0.0,900.0,648.0],"children":[]},
            {"name":"spine","kind":"<group>","bounds":[432.0,0.0,468.0,648.0],"children":[
                {"name":"Spine Title","kind":"<text frame>","bounds":[435.0,89.0,465.0,493.0]}
            ]},
            {"name":"background","kind":"<rectangle>","bounds":[-9.0,-9.0,909.0,657.0]}
        ]),
        default_fields(),
        json!([]),
        json!([]),
    );
    let cli = DesignCraftCli::new(fake_cli(&directory, &cli_script(&results)));

    let inspection = cli.inspect_template(&template).unwrap();
    let spine = inspection.panels_in_role(PanelRole::Spine);
    assert!(spine.iter().any(|item| item.name == "Spine Title"));
    let targets =
        crate::engines::print_cover::role_move_targets(&inspection.panels, PanelRole::Spine);
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].name, "spine");
    assert!(targets[0].is_group);
}

#[cfg(unix)]
#[test]
fn inspection_reads_group_content_items_for_slots_stories_and_spine_frames() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let results = inspection_results(
        1,
        false,
        json!([
            {"orientation":"vertical","position":432.0},
            {"orientation":"vertical","position":468.0}
        ]),
        json!([
            {"name":"back","kind":"<group>","bounds":[0.0,0.0,432.0,648.0],
             "content":{"items":[]}},
            {"name":"front","kind":"<group>","bounds":[468.0,0.0,900.0,648.0],
             "content":{"items":[
                {"id":11,"name":"Replace this picture","kind":"<rectangle>",
                 "bounds":[486.0,0.0,918.0,648.0],"story":77}
             ]}},
            {"name":"spine","kind":"<group>","bounds":[432.0,0.0,468.0,648.0],
             "content":{"items":[
                {"id":21,"name":"Spine Title","kind":"<text frame>",
                 "bounds":[435.0,89.0,465.0,493.0],"story":78}
             ]}},
            {"name":"background","kind":"<rectangle>","bounds":[-9.0,-9.0,909.0,657.0]}
        ]),
        default_fields(),
        json!([]),
        json!([]),
    );
    let cli = DesignCraftCli::new(fake_cli(&directory, &cli_script(&results)));

    let inspection = cli.inspect_template(&template).unwrap();
    let front = inspection
        .panels
        .iter()
        .find(|panel| panel.name == "Replace this picture")
        .expect("content item front frame");
    assert_eq!(front.id, Some(11));
    assert_eq!(front.role, Some(PanelRole::Front));
    assert_eq!(front.bounds_pt, Some([486.0, 0.0, 918.0, 648.0]));
    assert!(inspection.story_ids.contains(&77));
    assert!(inspection.story_ids.contains(&78));

    let artwork = crate::utilities::cover_template::front_artwork(&inspection.panels)
        .expect("front artwork frame from content items");
    assert_eq!(artwork.id, 11);
    let frames = spine_frames_from_facts(&inspection.facts());
    assert!(frames.iter().any(|frame| frame.name == "Spine Title"));
}

#[cfg(unix)]
#[test]
fn unnamed_spine_text_children_still_reach_the_safe_area_check() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let results = inspection_results(
        1,
        false,
        json!([
            {"orientation":"vertical","position":432.0},
            {"orientation":"vertical","position":468.0}
        ]),
        json!([
            {"name":"spine","kind":"<group>","bounds":[448.0,0.0,452.0,648.0],"children":[
                {"id":31,"kind":"<text frame>","bounds":[400.0,60.0,500.0,300.0]}
            ]}
        ]),
        default_fields(),
        json!([]),
        json!([]),
    );
    let cli = DesignCraftCli::new(fake_cli(&directory, &cli_script(&results)));

    let inspection = cli.inspect_template(&template).unwrap();
    let facts = inspection.facts();
    let unnamed = facts
        .panels
        .iter()
        .find(|panel| {
            panel.role == Some(PanelRole::Spine)
                && !panel.is_group
                && panel.name.contains("unnamed text frame #31")
        })
        .expect("unnamed spine text child must be retained for safety checks");

    let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed: Bleed::all(3.175),
        fold_safety_mm: 5.0,
        minimum_spine_lettering_mm: 6.35,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct { width_mm: 12.7 },
    })
    .unwrap();
    let problems = check_spine_frames(&geometry, &spine_frames_from_facts(&facts));
    assert!(
        problems.iter().any(|problem| problem.frame == unnamed.name),
        "unnamed wide child must be checked: {problems:?}"
    );
}

#[cfg(unix)]
#[test]
fn role_move_targets_use_named_frames_when_no_group_exists() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let results = inspection_results(
        1,
        false,
        json!([
            {"orientation":"vertical","position":432.0},
            {"orientation":"vertical","position":468.0}
        ]),
        json!([
            {"name":"Spine Title","kind":"<text frame>","bounds":[435.0,89.0,465.0,493.0]},
            {"name":"Spine Author","kind":"<text frame>","bounds":[437.0,484.0,463.0,622.0]}
        ]),
        default_fields(),
        json!([]),
        json!([]),
    );
    let cli = DesignCraftCli::new(fake_cli(&directory, &cli_script(&results)));

    let inspection = cli.inspect_template(&template).unwrap();
    let targets =
        crate::engines::print_cover::role_move_targets(&inspection.panels, PanelRole::Spine);
    assert_eq!(targets.len(), 2);
    assert!(targets.iter().all(|panel| !panel.is_group));
}

#[cfg(unix)]
#[test]
fn reports_font_and_link_problems() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let results = inspection_results(
        1,
        false,
        json!([
            {"orientation":"vertical","position":432.0},
            {"orientation":"vertical","position":468.0}
        ]),
        default_items(),
        default_fields(),
        json!([
            {"family":"Missing Serif","style":"Regular","missing":true,"styleMissing":false,
             "restrictedLicence":true,"bitmapOnly":false,"source":null,"matchStatus":"missing"}
        ]),
        json!([
            {"asset":32,"name":"front.png","path":"/private/front.png","storage":"linked",
             "status":"missing","refused":"file not found"}
        ]),
    );
    let cli = DesignCraftCli::new(fake_cli(&directory, &cli_script(&results)));

    let inspection = cli.inspect_template(&template).unwrap();
    let issues = inspection.blocking_issues();
    assert!(
        issues
            .iter()
            .any(|issue| issue.kind == DesignCraftResourceIssueKind::MissingFont)
    );
    assert!(
        issues
            .iter()
            .any(|issue| issue.kind == DesignCraftResourceIssueKind::RestrictedFont)
    );
    assert!(
        issues
            .iter()
            .any(|issue| issue.kind == DesignCraftResourceIssueKind::BrokenLink)
    );
}

#[cfg(unix)]
#[test]
fn preflight_reports_overset_and_missing_resources() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let results = json!({
        "errors": 1,
        "warnings": 0,
        "issues": [
            {"severity": "error", "kind": "overset", "message": "Overset text: 20 characters", "item": 14, "page": 0}
        ]
    });
    let cli = DesignCraftCli::new(fake_cli(&directory, &cli_script(&results)));

    let preflight = cli.preflight_template(&template).unwrap();
    assert_eq!(preflight.errors, 1);
    assert_eq!(preflight.issues.len(), 1);
    assert_eq!(preflight.issues[0].kind, "overset");
    assert_eq!(preflight.issues[0].item, Some(14));
}

#[test]
fn archive_envelope_rejects_wrong_mimetype_and_format_version() {
    let directory = TempDir::new().unwrap();
    let wrong_mimetype = directory.path().join("wrong-mimetype.designcraft");
    write_template(
        &wrong_mimetype,
        "application/zip",
        json!({"format":"designcraft","version":2}),
        json!({}),
    );
    assert!(matches!(
        validate_template_archive(&wrong_mimetype),
        Err(IrieBookError::DesignCraftTemplate(_))
    ));

    let wrong_version = directory.path().join("wrong-version.designcraft");
    write_template(
        &wrong_version,
        DESIGNCRAFT_MIMETYPE,
        json!({"format":"designcraft","version":99}),
        json!({}),
    );
    assert!(matches!(
        validate_template_archive(&wrong_version),
        Err(IrieBookError::DesignCraftTemplate(_))
    ));
}

#[test]
fn archive_envelope_rejects_missing_and_malformed_entries() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("broken.designcraft");
    let file = File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let stored = FileOptions::<()>::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(DESIGNCRAFT_MIMETYPE.as_bytes()).unwrap();
    zip.finish().unwrap();

    let error = validate_template_archive(&path).unwrap_err();
    assert!(error.to_string().contains("meta.json"));
}

#[cfg(unix)]
#[test]
fn unsupported_cli_version_is_actionable() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let script = "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  echo 'designcraft-cli 0.21.9'\n  exit 0\nfi\nexit 0\n";
    let cli = DesignCraftCli::new(fake_cli(&directory, script));

    let error = cli.inspect_template(&template).unwrap_err();
    assert!(matches!(error, IrieBookError::DesignCraftUnavailable(_)));
    assert!(error.to_string().contains("0.21.9"));
}

#[cfg(unix)]
#[test]
fn missing_cli_is_actionable() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let cli = DesignCraftCli::new(directory.path().join("does-not-exist"));

    let error = cli.inspect_template(&template).unwrap_err();
    assert!(matches!(error, IrieBookError::DesignCraftUnavailable(_)));
}

#[cfg(unix)]
#[test]
fn failed_and_malformed_cli_responses_are_reported() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);

    let failing = "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  echo 'designcraft-cli 0.22.0'\n  exit 0\nfi\necho 'preflight exploded' >&2\nexit 7\n";
    let error = DesignCraftCli::new(fake_cli(&directory, failing))
        .inspect_template(&template)
        .unwrap_err();
    assert!(matches!(error, IrieBookError::DesignCraftCommand(_)));
    assert!(error.to_string().contains("preflight exploded"));

    let malformed = "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  echo 'designcraft-cli 0.22.0'\n  exit 0\nfi\necho 'not json'\n";
    let error = DesignCraftCli::new(fake_cli(&directory, malformed))
        .inspect_template(&template)
        .unwrap_err();
    assert!(matches!(error, IrieBookError::DesignCraftCommand(_)));
}

#[cfg(unix)]
#[test]
#[ignore = "requires designcraft-cli"]
fn bundled_cover_starter_is_a_conformant_template() {
    use crate::engines::print_cover::check_template_conformance;
    let template =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/cover-starter.designcraft");
    let cli = DesignCraftCli::new(DEFAULT_EXECUTABLE);
    let inspection = cli.inspect_template(&template).unwrap();

    assert_eq!(inspection.page_count, 1);
    assert!(!inspection.facing_pages);
    for role in PanelRole::ALL {
        assert!(
            inspection
                .panels
                .iter()
                .any(|panel| panel.role == Some(role)),
            "missing starter role {role:?}"
        );
    }
    let uses: Vec<_> = inspection
        .fields
        .iter()
        .map(|field| (field.name.as_str(), field.uses))
        .collect();
    assert_eq!(
        uses,
        [
            ("Title", 2),
            ("Series", 1),
            ("VolumeDisplay", 2),
            ("SideVolumeDisplay", 2),
            ("Author", 4),
            ("Blurb", 1),
            ("FrontArtwork", 1),
            ("WrapArtwork", 1),
            ("ISBNBarcode", 1)
        ]
    );
    assert!(
        inspection
            .links
            .iter()
            .all(|link| link.status.as_deref() == Some("embedded"))
    );
    assert!(
        check_template_conformance(
            &inspection.facts(),
            crate::utilities::print_cover::PaperTrim {
                width_mm: 152.4,
                height_mm: 228.6,
            }
        )
        .is_empty()
    );
}

#[cfg(unix)]
#[test]
#[ignore = "requires designcraft-cli and the starter fonts"]
fn bundled_starter_places_a_generated_isbn_barcode_in_the_back_corner() {
    use crate::engines::barcode::tile_from_isbn;
    use crate::resource_access::barcode::render_barcode_tile;
    use crate::utilities::isbn::Isbn;

    let directory = tempfile::tempdir().unwrap();
    let barcode = directory.path().join("isbn-barcode.png");
    let tile = tile_from_isbn(&Isbn::parse("978-0-306-40615-7").unwrap());
    render_barcode_tile(&tile, &barcode).unwrap();
    let artwork = directory.path().join("front.png");
    image::RgbaImage::from_pixel(300, 450, image::Rgba([40, 20, 10, 255]))
        .save(&artwork)
        .unwrap();

    let template =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/cover-starter.designcraft");
    let cli = DesignCraftCli::new(DEFAULT_EXECUTABLE);
    let mut merge = CoverMergeFields::new("Moonlit Blood", "Jane Doe")
        .with_blurb("A kingdom without a king.")
        .with_isbn("978-0-306-40615-7")
        .with_isbn_barcode(&barcode);
    merge.front_artwork = Some(artwork.clone());
    merge.wrap_artwork = Some(artwork.clone());

    let with_barcode = directory.path().join("with-barcode.png");
    cli.render_front_png(&template, &with_barcode, &merge, 2)
        .unwrap();
    let with_barcode = image::open(with_barcode).unwrap().to_rgb8();

    // Authored barcode slot [45, 573.8268, 160, 633.8268] plus the 9 pt bleed.
    let inside = |image: &image::RgbImage, x: u32, y: u32| {
        let pixel = image.get_pixel(x, y);
        pixel[0] > 240 && pixel[1] > 240 && pixel[2] > 240
    };
    assert!(
        inside(&with_barcode, 110, 1170),
        "the generated tile's white padding must appear in the slot"
    );
    assert!(
        !inside(&with_barcode, 100, 1226),
        "the barcode must not turn the surrounding back cover white"
    );

    merge.isbn_barcode = None;
    let without_barcode = directory.path().join("without-barcode.png");
    cli.render_front_png(&template, &without_barcode, &merge, 2)
        .unwrap();
    let without_barcode = image::open(without_barcode).unwrap().to_rgb8();
    assert!(
        !inside(&without_barcode, 110, 1170),
        "a book without an ISBN must not gain a white barcode box"
    );
}

#[cfg(unix)]
#[test]
#[ignore = "requires designcraft-cli and the starter fonts"]
fn bundled_starter_renders_both_pdf_profile_trims() {
    use crate::utilities::print_cover::{PaperbackWrapSpec, SpineWidth};
    use crate::utilities::types::PdfPageProfile;

    let template =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/cover-starter.designcraft");
    let directory = TempDir::new().unwrap();
    let cli = DesignCraftCli::new(DEFAULT_EXECUTABLE);
    let inspection = cli.inspect_template(&template).unwrap();
    let baseline =
        crate::engines::print_cover::authored_template_baseline(&inspection.facts()).unwrap();
    let barcode = directory.path().join("isbn-barcode.png");
    crate::resource_access::barcode::render_barcode_tile(
        &crate::engines::barcode::tile_from_isbn(
            &crate::utilities::isbn::Isbn::parse("978-0-306-40615-7").unwrap(),
        ),
        &barcode,
    )
    .unwrap();
    let merge = CoverMergeFields::new("A Book", "An Author")
        .with_blurb(
            "[justify] A short **bold** \
             <span style=\"color: #dc2626; font-size: 15pt; text-transform: uppercase\">red loud</span> blurb.\n[right] The end.",
        )
        .with_isbn("978-0-306-40615-7")
        .with_isbn_barcode(&barcode);
    for profile in PdfPageProfile::ALL {
        let geometry = calculate_paperback_wrap(&PaperbackWrapSpec::perfect_bound(
            profile.trim_mm(),
            SpineWidth::Direct { width_mm: 19.05 },
        ))
        .unwrap();
        let plan = wrap_transform_plan(
            &baseline,
            &geometry,
            &inspection.panels,
            crate::utilities::cover_template::front_artwork(&inspection.panels),
        )
        .unwrap();
        assert!(plan.front_artwork.is_some());
        let barcode = plan.barcode.as_ref().expect("starter barcode slot");
        let mm = |value: f64| value * 72.0 / 25.4;
        assert!((barcode.to_pt[0] - mm(15.0)).abs() < 1e-6);
        assert!(
            (barcode.to_pt[3] - (geometry.page_height_mm * 72.0 / 25.4 - mm(5.0))).abs() < 1e-6
        );
        assert!((barcode.to_pt[2] - barcode.to_pt[0] - 115.0).abs() < 1e-6);
        assert!((barcode.to_pt[3] - barcode.to_pt[1] - 60.0).abs() < 1e-6);
        let support = plan
            .blurb_support
            .as_ref()
            .expect("the starter has a blurb support panel");
        assert!(support.padding_pt.iter().all(|gap| *gap > 0.0));
        let output = directory.path().join(format!("{}.pdf", profile.path_key()));
        let rendered = cli
            .render_wrap_pdf(&template, &output, &merge, &inspection, &plan)
            .unwrap();
        assert_eq!(rendered.overset_stories, 0);
        assert!(rendered.validation.valid, "{:?}", rendered.validation);
        if let Ok(proof) = std::env::var("BARCODE_WRAP_PROOF") {
            std::fs::copy(&output, format!("{proof}-{}.pdf", profile.path_key())).unwrap();
        }
    }
}

#[cfg(unix)]
#[test]
#[ignore = "requires designcraft-cli and the starter fonts"]
fn bundled_cover_starter_keeps_spine_frames_safe_on_a_narrow_spine() {
    use crate::engines::print_cover::{authored_template_baseline, fit_spine_frames};

    let template =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/cover-starter.designcraft");
    let cli = DesignCraftCli::new(DEFAULT_EXECUTABLE);
    let inspection = cli.inspect_template(&template).unwrap();
    let baseline = authored_template_baseline(&inspection.facts()).unwrap();
    let mut spec = PaperbackWrapSpec::perfect_bound(
        PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        SpineWidth::Direct { width_mm: 15.5 },
    );
    spec.fold_safety_mm = 2.5;
    let geometry = calculate_paperback_wrap(&spec).unwrap();
    let plan = wrap_transform_plan(&baseline, &geometry, &inspection.panels, None).unwrap();
    let mut frames = spine_frames_from_facts(&inspection.facts());
    fit_spine_frames(&mut frames, &plan);

    let problems = check_spine_frames(&geometry, &frames);
    assert!(problems.is_empty(), "{problems:?}");
}

#[cfg(unix)]
#[test]
fn stages_merges_and_exports_a_bleed_png() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let log = directory.path().join("calls.log");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  echo 'designcraft-cli 0.22.0'\n  exit 0\nfi\nprintf '%s\\n' \"$*\" >> '{}'\ncase \"$*\" in\n  *file.saveACopy*)\n    staged=$(printf '%s' \"$*\" | sed -n 's/.*\"path\":\"\\([^\"]*\\)\".*/\\1/p')\n    : > \"$staged\"\n    printf '{{}}\\n{{\"bytes\":1,\"path\":\"staged.designcraft\",\"warnings\":[]}}\\n' ;;\n  *data.merge*) echo '{{\"missingImages\":[],\"oversetStories\":1,\"pages\":1,\"records\":1,\"warnings\":[]}}' ;;\n  *) echo 'unexpected invocation' >&2; exit 9 ;;\nesac\n",
        log.display()
    );
    let output = directory.path().join("front.png");
    let image = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    image.save(&output).unwrap();
    let cli = DesignCraftCli::new(fake_cli(&directory, &script));
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author")
        .with_blurb("Line one.\nLine two.")
        .with_extra("Tagline", "A cover line.");

    let render = cli.render_front_png(&template, &output, &merge, 2).unwrap();
    assert_eq!(render.width_px, 1);
    assert_eq!(render.height_px, 1);
    assert_eq!(render.merge.records, 1);
    assert_eq!(render.merge.overset_stories, 1);
    assert!(render.staging_warnings.is_empty());

    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.contains("data.source.remove"));
    assert!(calls.contains("file.saveACopy"));
    assert!(calls.contains("data.merge"));
    assert!(calls.contains("--scale 2"));
    assert!(calls.contains("--export"));
    assert!(calls.contains("\"Title\":\"Synthetic Title\""));
    assert!(calls.contains("\"Author\":\"Synthetic Author\""));
    assert!(calls.contains("\"Series\":\"\""));
    assert!(calls.contains("\"Volume\":\"\""));
    assert!(calls.contains("\"VolumeDisplay\":\"\""));
    assert!(calls.contains("\"SideVolumeDisplay\":\"\""));
    assert!(calls.contains("\"Tagline\":\"A cover line.\""));
    assert!(calls.contains("\"Blurb\":\"Line one.\\nLine two.\""));
}

#[test]
fn front_render_rejects_invalid_blurb_markup_before_launching_the_cli() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let output = directory.path().join("front.png");
    let cli = DesignCraftCli::new(directory.path().join("missing-designcraft-cli"));
    let merge = CoverMergeFields::new("Title", "Author").with_blurb("**open");

    let error = cli
        .render_front_png(&template, &output, &merge, 2)
        .unwrap_err();
    assert!(matches!(error, IrieBookError::DesignCraftMerge(_)));
    assert!(error.to_string().contains("Blurb formatting"), "{error}");
}

#[cfg(unix)]
#[test]
fn front_render_requires_title_and_author() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let output = directory.path().join("front.png");
    let cli = DesignCraftCli::new(fake_cli(&directory, "#!/bin/sh\nexit 0\n"));
    let error = cli
        .render_front_png(&template, &output, &CoverMergeFields::new("", "Author"), 2)
        .unwrap_err();
    assert!(matches!(error, IrieBookError::DesignCraftMerge(_)));
    let error = cli
        .render_front_png(&template, &output, &CoverMergeFields::new("Title", " "), 2)
        .unwrap_err();
    assert!(matches!(error, IrieBookError::DesignCraftMerge(_)));
}

#[cfg(unix)]
#[test]
fn front_render_rejects_a_missing_or_invalid_png_export() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let log = directory.path().join("calls.log");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  echo 'designcraft-cli 0.22.0'\n  exit 0\nfi\nprintf '%s\\n' \"$*\" >> '{}'\ncase \"$*\" in\n  *file.saveACopy*)\n    staged=$(printf '%s' \"$*\" | sed -n 's/.*\"path\":\"\\([^\"]*\\)\".*/\\1/p')\n    : > \"$staged\"\n    printf '{{}}\\n{{\"bytes\":1,\"path\":\"staged.designcraft\",\"warnings\":[]}}\\n' ;;\n  *data.merge*) echo '{{\"missingImages\":[],\"oversetStories\":0,\"pages\":1,\"records\":1,\"warnings\":[]}}' ;;\nesac\n",
        log.display()
    );
    let cli = DesignCraftCli::new(fake_cli(&directory, &script));
    let output = directory.path().join("missing.png");
    let error = cli
        .render_front_png(
            &template,
            &output,
            &CoverMergeFields::new("Title", "Author"),
            2,
        )
        .unwrap_err();
    assert!(matches!(error, IrieBookError::FileRead { .. }));

    let invalid = directory.path().join("invalid.png");
    std::fs::write(&invalid, b"not a png").unwrap();
    let error = cli
        .render_front_png(
            &template,
            &invalid,
            &CoverMergeFields::new("Title", "Author"),
            2,
        )
        .unwrap_err();
    assert!(matches!(error, IrieBookError::DesignCraftCommand(_)));
}

#[cfg(unix)]
#[test]
fn wrap_render_applies_the_neutral_plan_and_validates_pdf() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let log = directory.path().join("calls.log");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  echo 'designcraft-cli 0.22.0'\n  exit 0\nfi\nprintf '%s\\n' \"$*\" >> '{}'\ncase \"$*\" in\n  validate-pdf*) echo '{{\"standard\":\"PDF/X-1a:2003\",\"valid\":true,\"issues\":[],\"warnings\":[]}}' ;;\n  *file.saveACopy*)\n    staged=$(printf '%s' \"$*\" | sed -n 's/.*\"path\":\"\\([^\"]*\\)\".*/\\1/p')\n    : > \"$staged\"\n    printf '{{}}\\n{{\"bytes\":1,\"path\":\"staged.designcraft\",\"warnings\":[]}}\\n' ;;\n  *data.merge*)\n    printf '{{\"missingImages\":[],\"oversetStories\":0,\"pages\":1,\"records\":1,\"warnings\":[]}}\\n{{\"width\":918}}\\n{{\"moved\":2}}\\n{{\"moved\":2}}\\n{{\"resized\":1}}\\nnull\\n{{\"path\":\"wrap.pdf\",\"bytes\":1,\"pages\":1,\"warnings\":[]}}\\n' ;;\n  *) echo 'unexpected' >&2; exit 9 ;;\nesac\n",
        log.display()
    );
    let cli = DesignCraftCli::new(fake_cli(&directory, &script));
    let inspection = DesignCraftInspection {
        archive: DesignCraftArchive {
            format_version: 2,
            generator: None,
            placeholders: vec![],
        },
        version: DesignCraftVersion {
            major: 0,
            minor: 22,
            patch: 0,
        },
        page_count: 1,
        facing_pages: false,
        page_width_pt: 900.0,
        page_height_pt: 648.0,
        fold_guides_x_pt: vec![432.0, 468.0],
        panels: vec![
            TemplatePanelFact {
                id: Some(8),
                name: "background".into(),
                kind: "<rectangle>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Background),
                bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
            },
            TemplatePanelFact {
                id: Some(10),
                name: "Front Title".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Front),
                bounds_pt: Some([488.0, 472.0, 880.0, 570.0]),
            },
            TemplatePanelFact {
                id: Some(14),
                name: "Front Author".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Front),
                bounds_pt: Some([488.0, 580.0, 880.0, 622.0]),
            },
            TemplatePanelFact {
                id: Some(20),
                name: "Spine Title".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Spine),
                bounds_pt: Some([435.0, 89.0, 465.0, 493.0]),
            },
            TemplatePanelFact {
                id: Some(22),
                name: "Spine Author".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Spine),
                bounds_pt: Some([437.0, 484.0, 463.0, 622.0]),
            },
        ],
        story_ids: vec![],
        fields: vec![],
        placeholders: vec![
            TemplatePlaceholderFact {
                field: FRONT_ARTWORK_FIELD.to_string(),
                role: TemplatePlaceholderRole::Image,
                anchor: TemplatePlaceholderAnchor::Item {
                    id: 13,
                    bounds_pt: Some([490.0, 474.0, 878.0, 568.0]),
                },
            },
            TemplatePlaceholderFact {
                field: WRAP_ARTWORK_FIELD.to_string(),
                role: TemplatePlaceholderRole::Image,
                anchor: TemplatePlaceholderAnchor::Item {
                    id: 14,
                    bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
                },
            },
        ],
        fonts: vec![],
        links: vec![],
    };
    let baseline = read_template_baseline(
        PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        900.0,
        648.0,
        &[432.0, 468.0],
    )
    .unwrap();
    let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed: Bleed::all(3.175),
        fold_safety_mm: 5.0,
        minimum_spine_lettering_mm: 6.35,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct { width_mm: 19.05 },
    })
    .unwrap();
    let plan = wrap_transform_plan(&baseline, &geometry, &inspection.panels, None).unwrap();
    let output = directory.path().join("wrap.pdf");
    let render = cli
        .render_wrap_pdf(
            &template,
            &output,
            &CoverMergeFields::new("Synthetic Title", "Synthetic Author"),
            &inspection,
            &plan,
        )
        .unwrap();
    assert!(render.validation.valid);
    assert_eq!(render.pages, 1);

    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.contains("layout.documentSetup"));
    assert!(calls.contains("\"width\":918"), "{calls}");
    assert!(calls.contains("\"bleed\":9"), "{calls}");
    assert!(calls.contains("transform.move"));
    assert!(calls.contains("\"ids\":[10,14]"));
    assert!(calls.contains("\"dx\":17.999"), "{calls}");
    assert!(calls.contains("\"ids\":[20,22]"));
    assert!(calls.contains("\"dx\":8.999"), "{calls}");
    assert!(calls.contains("transform.resize"));
    assert!(calls.contains("guide.move"));
    assert!(calls.contains("\"position\":486"), "{calls}");
    assert!(calls.contains("file.exportPdf"));
    assert!(calls.contains("validate-pdf"));
    assert!(calls.contains("--standard x1a"));
    assert!(calls.contains("\"standard\":\"x1a\""), "{calls}");
}

#[test]
fn wrap_warning_classes_block_only_finished_export_faults() {
    let overset = DesignCraftWrapWarning::classify(
        "page 1: 6 character(s) of the story in frame 22 do not fit it".into(),
    );
    assert_eq!(overset.kind, DesignCraftWrapWarningKind::Overset);

    let resource = DesignCraftWrapWarning::classify("missing image: artwork.png".into());
    assert_eq!(resource.kind, DesignCraftWrapWarningKind::Resource);

    let empty = DesignCraftWrapWarning::classify("frame 30 is emptyText".into());
    assert_eq!(empty.kind, DesignCraftWrapWarningKind::Other);
}

#[test]
fn panel_roles_cover_the_template_contract_and_case_variants() {
    assert_eq!(panel_role_from_name("back"), Some(PanelRole::Back));
    assert_eq!(panel_role_from_name("Back Blurb"), Some(PanelRole::Back));
    assert_eq!(panel_role_from_name("Front Title"), Some(PanelRole::Front));
    assert_eq!(panel_role_from_name("Spine Title"), Some(PanelRole::Spine));
    assert_eq!(
        panel_role_from_name("Full-Bleed Background"),
        Some(PanelRole::Background)
    );
    assert_eq!(panel_role_from_name("Unrelated"), None);
}

#[test]
fn version_parser_accepts_cli_prefix_and_suffixes() {
    assert_eq!(
        DesignCraftVersion::parse("designcraft-cli 0.22.0"),
        Some(DesignCraftVersion {
            major: 0,
            minor: 22,
            patch: 0
        })
    );
    assert_eq!(
        DesignCraftVersion::parse("DesignCraft 0.23.1-beta"),
        Some(DesignCraftVersion {
            major: 0,
            minor: 23,
            patch: 1
        })
    );
    assert!(
        !DesignCraftVersion {
            major: 0,
            minor: 21,
            patch: 9
        }
        .is_supported()
    );
    assert!(
        DesignCraftVersion {
            major: 0,
            minor: 22,
            patch: 0
        }
        .is_supported()
    );
}

#[test]
fn merge_payload_passes_cover_fields_verbatim_and_falls_back_for_volume_display() {
    let merge = CoverMergeFields::new("Title", "Author")
        .with_volume("3")
        .with_extra("Tagline", "Night");
    let payload = prepare_merge(&merge).unwrap().row;
    assert_eq!(payload["rows"][0]["VolumeDisplay"], "3");
    assert_eq!(payload["rows"][0]["SideVolumeDisplay"], "III");
    assert_eq!(payload["rows"][0]["Volume"], "3");
    assert_eq!(payload["rows"][0]["Tagline"], "Night");

    let explicit = merge.with_extra("VolumeDisplay", "CARTEA I");
    let row = &prepare_merge(&explicit).unwrap().row["rows"][0];
    assert_eq!(row["VolumeDisplay"], "CARTEA I");
    assert_eq!(row["SideVolumeDisplay"], "I");

    let explicit_side = explicit.with_extra("SideVolumeDisplay", "Cartea I");
    assert_eq!(
        prepare_merge(&explicit_side).unwrap().row["rows"][0]["SideVolumeDisplay"],
        "Cartea I"
    );
}

#[test]
fn merge_payload_keeps_edition_fields_above_colliding_extras() {
    let merge = CoverMergeFields::new("Edition Title", "Edition Author")
        .with_series("Edition Series")
        .with_volume("3")
        .with_blurb("Edition Blurb")
        .with_extra("Title", "Extra Title")
        .with_extra("Series", "Extra Series")
        .with_extra("Volume", "Extra Volume")
        .with_extra("Author", "Extra Author")
        .with_extra("Blurb", "Extra Blurb")
        .with_extra("Tagline", "Night")
        .with_extra("VolumeDisplay", "CARTEA I")
        .with_extra("SideVolumeDisplay", "I");
    let payload = prepare_merge(&merge).unwrap().row;
    let row = &payload["rows"][0];
    assert_eq!(row["Title"], "Edition Title");
    assert_eq!(row["Series"], "Edition Series");
    assert_eq!(row["Volume"], "3");
    assert_eq!(row["Author"], "Edition Author");
    assert_eq!(row["Blurb"], "Edition Blurb");
    assert_eq!(row["VolumeDisplay"], "CARTEA I");
    assert_eq!(row["SideVolumeDisplay"], "I");
    assert_eq!(row["Tagline"], "Night");
}

#[test]
fn merge_payload_includes_the_barcode_path_only_when_one_was_generated() {
    let merge = CoverMergeFields::new("Title", "Author");
    let row = &prepare_merge(&merge).unwrap().row["rows"][0];
    assert!(
        row.get("ISBNBarcode").is_none(),
        "an omitted optional image field must not be reported as a missing image"
    );

    let with_barcode = merge.with_isbn_barcode(std::path::PathBuf::from("/tmp/isbn-barcode.png"));
    let row = &prepare_merge(&with_barcode).unwrap().row["rows"][0];
    assert_eq!(row["ISBNBarcode"], "/tmp/isbn-barcode.png");
}

#[test]
fn prepare_merge_strips_blurb_markup_and_keeps_other_fields_literal() {
    let merge = CoverMergeFields::new("Title", "Author")
        .with_blurb("[justify] **Bold** blurb\n[right] End")
        .with_extra("Tagline", "[right] **Tag**");
    let prepared = prepare_merge(&merge).unwrap();
    let row = &prepared.row["rows"][0];

    assert_eq!(row["Blurb"], "Bold blurb\nEnd");
    assert_eq!(row["Tagline"], "[right] **Tag**");
    assert!(!prepared.rich_text.contains_key("Tagline"));
    let rich = prepared.rich_text.get("Blurb").unwrap();
    assert_eq!(
        rich.paragraphs[0].alignment,
        Some(ParagraphAlignment::Justify)
    );
    assert_eq!(
        rich.paragraphs[1].alignment,
        Some(ParagraphAlignment::Right)
    );
    assert!(rich.spans.iter().any(|span| span.bold));
}

#[test]
fn prepare_merge_strips_span_markup_from_the_blurb() {
    let merge = CoverMergeFields::new("Title", "Author")
        .with_blurb("<span style=\"color: #ff0000; font-size: 18pt\">Red gold</span> plain");
    let prepared = prepare_merge(&merge).unwrap();
    let row = &prepared.row["rows"][0];
    assert_eq!(row["Blurb"], "Red gold plain");
    let rich = prepared.rich_text.get("Blurb").unwrap();
    assert_eq!(rich.spans.len(), 1);
    assert_eq!(rich.spans[0].color.as_deref(), Some("#ff0000"));
    assert_eq!(rich.spans[0].size_pt, Some(18.0));
}

#[test]
fn prepare_merge_transforms_blurb_case_before_offsetting_color_spans() {
    let merge = CoverMergeFields::new("Title", "Author")
        .with_blurb("<span style=\"color:#ff0000;text-transform:uppercase\">straße</span> plain");
    let prepared = prepare_merge(&merge).unwrap();
    let row = &prepared.row["rows"][0];
    assert_eq!(row["Blurb"], "STRASSE plain");
    let rich = prepared.rich_text.get("Blurb").unwrap();
    assert_eq!(rich.spans.len(), 1);
    assert_eq!(rich.spans[0].start_byte, 0);
    assert_eq!(rich.spans[0].end_byte, "STRASSE".len());
    assert_eq!(rich.spans[0].color.as_deref(), Some("#ff0000"));
}

#[test]
fn prepare_merge_applies_text_transform_without_formatting_commands() {
    let merge = CoverMergeFields::new("Title", "Author")
        .with_blurb("<span style=\"text-transform:lowercase\">LOUD</span> words");
    let prepared = prepare_merge(&merge).unwrap();
    assert_eq!(prepared.row["rows"][0]["Blurb"], "loud words");
    assert!(!prepared.rich_text.contains_key("Blurb"));
}

#[test]
fn prepare_merge_reports_invalid_blurb_markup() {
    let merge = CoverMergeFields::new("Title", "Author").with_blurb("**open");
    let error = prepare_merge(&merge).unwrap_err();
    assert!(matches!(error, IrieBookError::DesignCraftMerge(_)));
    assert!(
        error.to_string().contains("Blurb formatting: paragraph 1"),
        "{error}"
    );
}

#[test]
fn rich_text_commands_target_the_blurb_story_with_byte_offsets() {
    let rich = parse_rich_text("[justify] **Bold** blurb\n[right] End").unwrap();
    let placeholders = [TemplatePlaceholderFact {
        field: "Blurb".to_string(),
        role: TemplatePlaceholderRole::Text,
        anchor: TemplatePlaceholderAnchor::Text {
            story: 12,
            start: 10,
            end: 19,
        },
    }];
    let commands = rich_text_commands(
        &placeholders,
        &BTreeMap::from([("Blurb".to_string(), rich)]),
        0,
    )
    .unwrap();

    assert!(
        commands
            .iter()
            .any(|command| command == "type.align={\"align\":\"leftJustified\"}")
    );
    assert!(
        commands
            .iter()
            .any(|command| command == "type.align={\"align\":\"right\"}")
    );
    assert!(
        commands
            .iter()
            .any(|command| command == "type.bold={\"on\":true}")
    );
    for (anchor, focus) in [(10, 10), (10, 14), (21, 21)] {
        assert!(
            commands.iter().any(|command| {
                command
                    .strip_prefix("text.select=")
                    .and_then(|json| serde_json::from_str::<Value>(json).ok())
                    .is_some_and(|value| {
                        value["story"] == 12 && value["anchor"] == anchor && value["focus"] == focus
                    })
            }),
            "missing text selection {anchor}..{focus}: {commands:?}"
        );
    }
}

#[test]
fn rich_text_commands_create_swatches_and_apply_color_and_size() {
    let rich = parse_rich_text(
        "<span style=\"color:#ff0000;font-size:18pt\">hot</span>          <span style=\"color:#0000ff\">cool</span>          <span style=\"font-size:12pt\">small</span>",
    )
    .unwrap();
    let placeholders = [TemplatePlaceholderFact {
        field: "Blurb".to_string(),
        role: TemplatePlaceholderRole::Text,
        anchor: TemplatePlaceholderAnchor::Text {
            story: 12,
            start: 5,
            end: 20,
        },
    }];
    let commands = rich_text_commands(
        &placeholders,
        &BTreeMap::from([("Blurb".to_string(), rich)]),
        1,
    )
    .unwrap();

    let swatches: Vec<Value> = commands
        .iter()
        .filter_map(|command| command.strip_prefix("swatch.create="))
        .map(|json| serde_json::from_str(json).unwrap())
        .collect();
    assert_eq!(swatches.len(), 2);
    assert_eq!(swatches[0]["color"], "#ff0000");
    assert_eq!(swatches[0]["name"], "IrieBook blurb ff0000");
    assert_eq!(swatches[1]["color"], "#0000ff");
    assert_eq!(swatches[1]["name"], "IrieBook blurb 0000ff");

    let characters: Vec<Value> = commands
        .iter()
        .filter_map(|command| command.strip_prefix("type.char="))
        .map(|json| serde_json::from_str(json).unwrap())
        .collect();
    assert_eq!(characters.len(), 3);
    assert_eq!(characters[0]["attrs"]["fill"], "$1.name");
    assert_eq!(characters[0]["attrs"]["size"], 18.0);
    assert_eq!(characters[1]["attrs"]["fill"], "$2.name");
    assert!(characters[1]["attrs"].get("size").is_none());
    assert!(characters[2]["attrs"].get("fill").is_none());
    assert_eq!(characters[2]["attrs"]["size"], 12.0);
}

#[test]
fn rich_text_commands_do_not_duplicate_the_same_placeholder_target() {
    let rich = parse_rich_text("[right] End").unwrap();
    let placeholder = TemplatePlaceholderFact {
        field: "Blurb".to_string(),
        role: TemplatePlaceholderRole::Text,
        anchor: TemplatePlaceholderAnchor::Text {
            story: 12,
            start: 0,
            end: 9,
        },
    };
    let commands = rich_text_commands(
        &[placeholder.clone(), placeholder],
        &BTreeMap::from([("Blurb".to_string(), rich)]),
        0,
    )
    .unwrap();
    assert_eq!(
        commands
            .iter()
            .filter(|command| command.starts_with("type.align="))
            .count(),
        1
    );
}

#[test]
fn no_break_commands_target_merged_blurb_hyphens_at_their_story_offsets() {
    let merge =
        CoverMergeFields::new("Title", "Author").with_blurb("Încă mai speră să-l străbată.");
    let prepared = prepare_merge(&merge).unwrap();
    let placeholders = [TemplatePlaceholderFact {
        field: "Blurb".to_string(),
        role: TemplatePlaceholderRole::Text,
        anchor: TemplatePlaceholderAnchor::Text {
            story: 12,
            start: 10,
            end: 19,
        },
    }];

    let commands = no_break_commands(&placeholders, &prepared).unwrap();

    assert_eq!(commands.len(), 2, "{commands:?}");
    let select: Value = commands[0]
        .strip_prefix("text.select=")
        .and_then(|json| serde_json::from_str(json).ok())
        .expect("first command selects the hyphen");
    assert_eq!(select["story"], 12);
    assert_eq!(select["anchor"], 31);
    assert_eq!(select["focus"], 32);
    assert_eq!(commands[1], "type.char={\"attrs\":{\"noBreak\":true}}");
}

#[test]
fn no_break_commands_ignore_fields_the_rule_does_not_cover() {
    let merge = CoverMergeFields::new("Omul-Păianjen", "Andre-Rene").with_blurb("Fără bind.");
    let prepared = prepare_merge(&merge).unwrap();
    let placeholders = [
        TemplatePlaceholderFact {
            field: "Title".to_string(),
            role: TemplatePlaceholderRole::Text,
            anchor: TemplatePlaceholderAnchor::Text {
                story: 20,
                start: 0,
                end: 13,
            },
        },
        TemplatePlaceholderFact {
            field: "Blurb".to_string(),
            role: TemplatePlaceholderRole::Text,
            anchor: TemplatePlaceholderAnchor::Text {
                story: 12,
                start: 0,
                end: 9,
            },
        },
    ];

    assert!(
        no_break_commands(&placeholders, &prepared)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn no_break_commands_do_not_duplicate_the_same_placeholder_target() {
    let merge = CoverMergeFields::new("Title", "Author").with_blurb("să-l");
    let prepared = prepare_merge(&merge).unwrap();
    let placeholder = TemplatePlaceholderFact {
        field: "Blurb".to_string(),
        role: TemplatePlaceholderRole::Text,
        anchor: TemplatePlaceholderAnchor::Text {
            story: 12,
            start: 0,
            end: 4,
        },
    };

    let commands = no_break_commands(&[placeholder.clone(), placeholder], &prepared).unwrap();

    assert_eq!(commands.len(), 2, "{commands:?}");
}

#[test]
fn no_break_commands_anchor_on_the_hyphen_after_markup_is_stripped() {
    // The merge row holds the dialect's plain text, so the anchor must land on
    // the hyphen in "să-l", not on the markup that disappeared before it.
    let merge = CoverMergeFields::new("Title", "Author").with_blurb("**să-l** străbată");
    let prepared = prepare_merge(&merge).unwrap();
    let placeholders = [TemplatePlaceholderFact {
        field: "Blurb".to_string(),
        role: TemplatePlaceholderRole::Text,
        anchor: TemplatePlaceholderAnchor::Text {
            story: 12,
            start: 0,
            end: 16,
        },
    }];

    let commands = no_break_commands(&placeholders, &prepared).unwrap();

    assert_eq!(commands.len(), 2, "{commands:?}");
    let select: Value = commands[0]
        .strip_prefix("text.select=")
        .and_then(|json| serde_json::from_str(json).ok())
        .expect("first command selects the hyphen");
    assert_eq!(select["anchor"], 3);
    assert_eq!(select["focus"], 4);
}

#[test]
fn emphasis_and_no_break_combine_on_the_same_hyphenated_word() {
    let merge = CoverMergeFields::new("Title", "Author").with_blurb("**să-l** străbată");
    let prepared = prepare_merge(&merge).unwrap();
    let placeholders = [TemplatePlaceholderFact {
        field: "Blurb".to_string(),
        role: TemplatePlaceholderRole::Text,
        anchor: TemplatePlaceholderAnchor::Text {
            story: 12,
            start: 0,
            end: 16,
        },
    }];

    let emphasis = rich_text_commands(&placeholders, &prepared.rich_text, 0).unwrap();
    let no_break = no_break_commands(&placeholders, &prepared).unwrap();

    assert!(
        emphasis
            .iter()
            .any(|command| command == "type.bold={\"on\":true}"),
        "{emphasis:?}"
    );
    let bold_at = emphasis
        .iter()
        .position(|command| command == "type.bold={\"on\":true}")
        .unwrap();
    let no_break_at = emphasis.len()
        + no_break
            .iter()
            .position(|command| command.starts_with("type.char="))
            .expect("no-break patch");
    assert!(
        bold_at < no_break_at,
        "emphasis must run before the No Break patch: {emphasis:?} {no_break:?}"
    );
    // The two selections overlap: the whole word is bolded, the hyphen patched.
    assert!(
        emphasis.iter().any(|command| command
            .strip_prefix("text.select=")
            .and_then(|json| serde_json::from_str::<Value>(json).ok())
            .is_some_and(|value| value["anchor"] == 0 && value["focus"] == 5)),
        "{emphasis:?}"
    );
    assert!(
        no_break.iter().any(|command| command
            .strip_prefix("text.select=")
            .and_then(|json| serde_json::from_str::<Value>(json).ok())
            .is_some_and(|value| value["anchor"] == 3 && value["focus"] == 4)),
        "{no_break:?}"
    );
}

#[test]
fn treatments_refuse_a_field_placed_twice_in_one_story() {
    let placeholders = [
        TemplatePlaceholderFact {
            field: "Blurb".to_string(),
            role: TemplatePlaceholderRole::Text,
            anchor: TemplatePlaceholderAnchor::Text {
                story: 12,
                start: 0,
                end: 9,
            },
        },
        TemplatePlaceholderFact {
            field: "Blurb".to_string(),
            role: TemplatePlaceholderRole::Text,
            anchor: TemplatePlaceholderAnchor::Text {
                story: 12,
                start: 40,
                end: 49,
            },
        },
    ];

    let rich = BTreeMap::from([("Blurb".to_string(), parse_rich_text("[right] End").unwrap())]);
    let rich_error = rich_text_commands(&placeholders, &rich, 0).unwrap_err();
    assert!(
        rich_error
            .to_string()
            .contains("more than once in story 12"),
        "{rich_error}"
    );

    let merge = CoverMergeFields::new("Title", "Author").with_blurb("să-l");
    let prepared = prepare_merge(&merge).unwrap();
    let no_break_error = no_break_commands(&placeholders, &prepared).unwrap_err();
    assert!(
        no_break_error
            .to_string()
            .contains("more than once in story 12"),
        "{no_break_error}"
    );
}

#[cfg(unix)]
#[test]
fn front_render_sends_blurb_formatting_commands_after_the_merge() {
    let directory = TempDir::new().unwrap();
    let template = template_with_blurb_placeholder(&directory);
    let log = directory.path().join("calls.log");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  echo 'designcraft-cli 0.22.0'\n  exit 0\nfi\nprintf '%s\\n' \"$*\" >> '{}'\ncase \"$*\" in\n  *file.saveACopy*)\n    staged=$(printf '%s' \"$*\" | sed -n 's/.*\"path\":\"\\([^\"]*\\)\".*/\\1/p')\n    : > \"$staged\"\n    printf '{{}}\\n{{\"bytes\":1,\"path\":\"staged.designcraft\",\"warnings\":[]}}\\n' ;;\n  *data.merge*)\n    printf '{{\"missingImages\":[],\"oversetStories\":0,\"pages\":1,\"records\":1,\"warnings\":[]}}\\n{{\"changed\":1}}\\n{{\"changed\":1}}\\n{{\"changed\":1}}\\n{{\"changed\":1}}\\n' ;;\n  *) echo 'unexpected invocation' >&2; exit 9 ;;\nesac\n",
        log.display()
    );
    let output = directory.path().join("front.png");
    let image = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    image.save(&output).unwrap();
    let cli = DesignCraftCli::new(fake_cli(&directory, &script));
    let merge = CoverMergeFields::new("Title", "Author").with_blurb("[right] **Bold** blurb");

    let render = cli.render_front_png(&template, &output, &merge, 2).unwrap();
    assert_eq!(render.merge.records, 1);

    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.contains("\"Blurb\":\"Bold blurb\""), "{calls}");
    assert!(calls.contains("type.align"), "{calls}");
    assert!(calls.contains("\"align\":\"right\""), "{calls}");
    assert!(calls.contains("type.bold"), "{calls}");
    assert!(calls.contains("text.select"), "{calls}");
}

#[cfg(unix)]
#[test]
fn validate_pdf_refuses_a_standard_other_than_the_wrap_contract() {
    let directory = TempDir::new().unwrap();
    let script = "#!/bin/sh\necho '{\"standard\":\"PDF/X-4\",\"valid\":true,\"issues\":[],\"warnings\":[]}'\n";
    let cli = DesignCraftCli::new(fake_cli(&directory, script));
    let path = directory.path().join("wrap.pdf");
    std::fs::write(&path, b"%PDF-1.4\n").unwrap();

    let error = cli.validate_pdf(&path).unwrap_err();

    assert!(
        error.to_string().contains("PDF/X-4"),
        "unexpected error: {error}"
    );
}

#[cfg(unix)]
#[test]
fn wrap_render_fits_the_support_panel_to_the_merged_blurb() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let log = directory.path().join("calls.log");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'designcraft-cli 0.22.0'; exit 0; fi\nprintf '%s\\n' \"$*\" >> '{}'\ncase \"$1\" in\n  validate-pdf*) echo '{{\"standard\":\"PDF/X-1a:2003\",\"valid\":true,\"issues\":[],\"warnings\":[]}}'; exit 0 ;;\nesac\nwhile [ $# -gt 0 ]; do\n  case \"$1\" in\n    --in) shift 2 ;;\n    --cmd)\n      cmd=$2\n      case \"$cmd\" in\n        file.saveACopy=*)\n          path=$(printf '%s' \"$cmd\" | sed -n 's/.*\"path\":\"\\([^\"]*\\)\".*/\\1/p')\n          : > \"$path\"\n          printf '{{\"bytes\":1,\"warnings\":[]}}\\n' ;;\n        data.merge=*) echo '{{\"missingImages\":[],\"oversetStories\":0,\"pages\":1,\"records\":1,\"warnings\":[]}}' ;;\n        document.inspect*) echo '{{\"pageCount\":1,\"settings\":{{}},\"spreads\":[{{\"items\":[{{\"id\":43,\"kind\":\"<group>\",\"bounds\":[0,0,432,648],\"children\":[{{\"id\":12,\"name\":\"Back Blurb\",\"kind\":\"<text frame>\",\"bounds\":[45,40,387,585.706]}},{{\"id\":11,\"name\":\"Back Blurb Support\",\"kind\":\"<rectangle>\",\"bounds\":[1,-4,431,644]}}]}}]}}]}}' ;;\n        file.exportPdf=*) echo '{{\"path\":\"wrap.pdf\",\"bytes\":1,\"pages\":1,\"warnings\":[]}}' ;;\n        *) echo '{{\"changed\":1}}' ;;\n      esac\n      shift 2 ;;\n    *) shift ;;\n  esac\ndone\n",
        log.display()
    );
    let cli = DesignCraftCli::new(fake_cli(&directory, &script));
    let inspection = DesignCraftInspection {
        archive: DesignCraftArchive {
            format_version: 2,
            generator: None,
            placeholders: vec![],
        },
        version: DesignCraftVersion {
            major: 0,
            minor: 22,
            patch: 0,
        },
        page_count: 1,
        facing_pages: false,
        page_width_pt: 900.0,
        page_height_pt: 648.0,
        fold_guides_x_pt: vec![432.0, 468.0],
        panels: vec![
            TemplatePanelFact {
                id: Some(8),
                name: "background".into(),
                kind: "<rectangle>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Background),
                bounds_pt: Some([-9.0, -9.0, 927.0, 657.0]),
            },
            TemplatePanelFact {
                id: Some(12),
                name: "Back Blurb".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Back),
                bounds_pt: Some([45.0, 40.0, 387.0, 600.0]),
            },
            TemplatePanelFact {
                id: Some(11),
                name: "Back Blurb Support".into(),
                kind: "<rectangle>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Back),
                bounds_pt: Some([1.0, -4.0, 431.0, 644.0]),
            },
            TemplatePanelFact {
                id: Some(20),
                name: "front-title".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Front),
                bounds_pt: None,
            },
        ],
        story_ids: vec![],
        fields: vec![],
        placeholders: vec![],
        fonts: vec![],
        links: vec![],
    };
    let baseline = read_template_baseline(
        PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        900.0,
        648.0,
        &[432.0, 468.0],
    )
    .unwrap();
    let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed: Bleed::all(3.175),
        fold_safety_mm: 5.0,
        minimum_spine_lettering_mm: 6.35,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct { width_mm: 19.05 },
    })
    .unwrap();
    let plan = wrap_transform_plan(&baseline, &geometry, &inspection.panels, None).unwrap();
    assert!(plan.blurb_support.is_some());
    let output = directory.path().join("wrap.pdf");

    let render = cli
        .render_wrap_pdf(
            &template,
            &output,
            &CoverMergeFields::new("Synthetic Title", "Synthetic Author"),
            &inspection,
            &plan,
        )
        .unwrap();

    assert!(render.validation.valid);
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.contains("object.textFrameOptions"), "{calls}");
    assert!(calls.contains("\"autoSize\":\"heightOnly\""), "{calls}");
    assert!(calls.contains("document.inspect"), "{calls}");
    assert!(calls.contains("\"ids\":[11]"), "{calls}");
    assert!(calls.contains("629.706"), "{calls}");
    let inspect_at = calls.find("document.inspect").unwrap();
    let resize_at = calls.find("\"ids\":[11]").unwrap();
    let export_at = calls.rfind("file.exportPdf").unwrap();
    assert!(inspect_at < resize_at && resize_at < export_at, "{calls}");
}
