use super::*;
use crate::engines::print_cover::{
    calculate_paperback_wrap, read_template_baseline, wrap_transform_plan,
};
use crate::utilities::cover_metadata::CoverMergeFields;
use crate::utilities::print_cover::{
    Bleed, PanelRole, PaperTrim, PaperbackBinding, PaperbackWrapSpec, SpineWidth,
};
use serde_json::json;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use tempfile::TempDir;
use zip::write::FileOptions;

fn valid_template(directory: &TempDir) -> PathBuf {
    let path = directory.path().join("wrap.designcraft");
    let file = File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let stored = FileOptions::<()>::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(DESIGNCRAFT_MIMETYPE.as_bytes()).unwrap();
    let deflated =
        FileOptions::<()>::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("meta.json", deflated).unwrap();
    zip.write_all(
        serde_json::to_string(&json!({
            "format": "designcraft",
            "generator": "DesignCraft test",
            "version": 2
        }))
        .unwrap()
        .as_bytes(),
    )
    .unwrap();
    zip.start_file("document.json", deflated).unwrap();
    zip.write_all(
        serde_json::to_string(&json!({"settings": {"facingPages": false}, "spreads": []}))
            .unwrap()
            .as_bytes(),
    )
    .unwrap();
    zip.finish().unwrap();
    path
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
#[test]
fn wrap_render_matches_story_results_when_cli_splits_export_lines() {
    let directory = TempDir::new().unwrap();
    let template = valid_template(&directory);
    let log = directory.path().join("calls.log");
    let script = r#"#!/bin/sh
if [ "$1" = "--version" ]; then
  echo 'designcraft-cli 0.23.0'
  exit 0
fi
printf '%s\n' "$*" >> 'LOG_PATH'
case "$1" in
  validate-pdf*)
    echo '{"standard":"PDF/X-1a:2003","valid":true,"issues":[],"warnings":[]}'
    exit 0
    ;;
esac
while [ $# -gt 0 ]; do
  case "$1" in
    --in) shift 2 ;;
    --cmd)
      cmd=$2
      case "$cmd" in
        file.saveACopy=*)
          path=$(printf '%s' "$cmd" | sed -n 's/.*"path":"\([^"]*\)".*/\1/p')
          : > "$path"
          printf '{"bytes":1,"path":"%s","warnings":[]}\n' "$path"
          printf '{"bytes":1,"warnings":[],"wrote":"%s"}\n' "$path"
          ;;
        data.merge=*)
          echo '{"missingImages":[],"oversetStories":0,"pages":1,"records":1,"warnings":[]}'
          ;;
        document.inspect*)
          echo '{"pageCount":1,"settings":{},"spreads":[{"items":[{"id":43,"kind":"<group>","bounds":[0,0,432,648],"children":[{"id":12,"name":"Back Blurb","kind":"<text frame>","bounds":[45,40,387,585.706]},{"id":11,"name":"Back Blurb Support","kind":"<rectangle>","bounds":[1,-4,431,644]}]}]}]}'
          ;;
        story.get=*)
          story=$(printf '%s' "$cmd" | sed -n 's/.*"story":\([0-9][0-9]*\).*/\1/p')
          printf '{"direction":"leftToRight","frames":[12],"id":%s,"length":0,"lines":0,"overset":null,"oversetChars":null,"paragraphs":0,"text":"","vertical":false}\n' "$story"
          ;;
        file.exportPdf=*)
          echo '{"bytes":1,"pages":1,"path":"wrap.pdf","warnings":[]}'
          echo '{"bytes":1,"pages":1,"warnings":[],"wrote":"wrap.pdf"}'
          ;;
        transform.resize=*)
          echo '{"resized":1}'
          ;;
        *)
          echo '{"changed":1}'
          ;;
      esac
      shift 2
      ;;
    *) shift ;;
  esac
done
"#
    .replace("LOG_PATH", &log.display().to_string());
    let cli = DesignCraftCli::new(fake_cli(&directory, &script));
    let inspection = DesignCraftInspection {
        archive: DesignCraftArchive {
            format_version: 2,
            generator: None,
            placeholders: vec![],
        },
        version: DesignCraftVersion {
            major: 0,
            minor: 23,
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
        story_ids: vec![13, 20],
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
    assert_eq!(render.overset_stories, 0);
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.contains("story.get"));
}
