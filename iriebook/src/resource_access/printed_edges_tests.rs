use super::*;
use crate::engines::print_cover::calculate_paperback_wrap;
use crate::engines::printed_edges::printed_edges_plan;
use crate::resource_access::edge_artwork::StagedEdgeArtwork;
use crate::utilities::print_cover::{
    Bleed, PaperTrim, PaperbackBinding, PaperbackWrapSpec, SpineWidth,
};
use crate::utilities::printed_edges::PrintedEdgeDigests;
use std::fs;
use tempfile::TempDir;

fn plan() -> PrintedEdgesPlan {
    let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed: Bleed::all(3.0),
        fold_safety_mm: 0.0,
        minimum_spine_lettering_mm: 0.0,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct { width_mm: 20.0 },
    })
    .unwrap();
    printed_edges_plan(&geometry).unwrap()
}

fn images(directory: &TempDir) -> StagedEdgeArtwork {
    let top = directory.path().join("top.jpg");
    let side = directory.path().join("side.jpg");
    let bottom = directory.path().join("bottom.jpg");
    for path in [&top, &side, &bottom] {
        fs::write(path, b"picture").unwrap();
    }
    StagedEdgeArtwork {
        top,
        side,
        bottom,
        digests: PrintedEdgeDigests::default(),
    }
}

fn fake_cli(directory: &TempDir, args_file: &Path, export_json: &str) -> PathBuf {
    let path = directory.path().join("fake-designcraft");
    let script = format!(
        "#!/bin/sh\n\
         if [ \"$1\" = \"--version\" ]; then\n  echo 'designcraft-cli 0.22.0'\n  exit 0\nfi\n\
         if [ \"$1\" = \"validate-pdf\" ]; then\n  echo '{{\"standard\":\"PDF/X-1a:2003\",\"valid\":true,\"issues\":[],\"warnings\":[]}}'\n  exit 0\nfi\n\
         printf '%s\\n' \"$@\" >> '{}'\n\
         echo '{}'\n",
        args_file.display(),
        export_json
    );
    fs::write(&path, script).unwrap();
    let mut permissions = fs::metadata(&path).unwrap().permissions();
    use std::os::unix::fs::PermissionsExt;
    permissions.set_mode(0o755);
    fs::set_permissions(&path, permissions).unwrap();
    path
}

#[test]
fn one_blank_document_gets_three_pages_with_the_plan_sizes() {
    let directory = TempDir::new().unwrap();
    let args = directory.path().join("args.txt");
    let cli = DesignCraftCli::new(fake_cli(
        &directory,
        &args,
        "{\"bytes\":10,\"pages\":3,\"path\":\"out.pdf\",\"warnings\":[]}",
    ));
    let output = directory.path().join("printed_edges.pdf");

    let render = cli
        .render_printed_edges_pdf(&images(&directory), &plan(), &output, "Title", "Author")
        .unwrap();

    assert_eq!(render.pages, 3);
    assert!(render.validation.valid);
    let recorded = fs::read_to_string(&args).unwrap();
    assert!(recorded.contains("file.new="));
    assert!(recorded.contains("\"pages\":3"));
    assert!(recorded.contains("layout.pageSize="));
    assert!(recorded.contains("\"pages\":[1]"));
    assert!(recorded.contains("\"pages\":[2]"));
    assert!(recorded.contains("\"pages\":[3]"));
    assert!(recorded.contains("frame.create="));
    assert!(recorded.contains("file.place="));
    assert!(recorded.contains("object.fit="));
    assert!(recorded.contains("file.exportPdf="));
    assert!(!recorded.lines().any(|line| line == "--in"));
}

#[test]
fn multi_line_export_results_are_accepted_when_the_final_line_omits_path() {
    let directory = TempDir::new().unwrap();
    let args = directory.path().join("args.txt");
    let cli = DesignCraftCli::new(fake_cli(
        &directory,
        &args,
        "{\"bytes\":10,\"pages\":3,\"path\":\"out.pdf\",\"warnings\":[]}\n\
         {\"bytes\":10,\"pages\":3,\"warnings\":[],\"wrote\":\"out.pdf\"}",
    ));
    let output = directory.path().join("printed_edges.pdf");

    let render = cli
        .render_printed_edges_pdf(&images(&directory), &plan(), &output, "Title", "Author")
        .unwrap();

    assert_eq!(render.pages, 3);
    assert!(render.validation.valid);
}

#[test]
fn an_export_with_the_wrong_page_count_is_refused() {
    let directory = TempDir::new().unwrap();
    let args = directory.path().join("args.txt");
    let cli = DesignCraftCli::new(fake_cli(
        &directory,
        &args,
        "{\"bytes\":10,\"pages\":2,\"path\":\"out.pdf\",\"warnings\":[]}",
    ));
    let error = cli
        .render_printed_edges_pdf(
            &images(&directory),
            &plan(),
            &directory.path().join("printed_edges.pdf"),
            "Title",
            "Author",
        )
        .unwrap_err();
    assert!(matches!(error, IrieBookError::DesignCraftCommand(_)));
}

#[test]
#[ignore = "requires designcraft-cli 0.22.0 or newer"]
fn the_real_cli_writes_three_pages_with_the_planned_sizes() {
    use image::{Rgb, RgbImage};
    use lopdf::Object;

    let directory = TempDir::new().unwrap();
    let paths: Vec<_> = ["top", "side", "bottom"]
        .into_iter()
        .map(|name| {
            let path = directory.path().join(format!("{name}.jpg"));
            RgbImage::from_pixel(900, 600, Rgb([120, 40, 20]))
                .save(&path)
                .unwrap();
            path
        })
        .collect();
    let images = StagedEdgeArtwork {
        top: paths[0].clone(),
        side: paths[1].clone(),
        bottom: paths[2].clone(),
        digests: PrintedEdgeDigests::default(),
    };
    let plan = plan();
    let output = directory.path().join("printed_edges.pdf");

    let render = DesignCraftCli::from_path()
        .render_printed_edges_pdf(&images, &plan, &output, "Title", "Author")
        .unwrap();
    assert_eq!(render.pages, 3);
    assert!(render.validation.valid, "{:?}", render.validation.issues);

    let document = lopdf::Document::load(&output).unwrap();
    let pages = document.get_pages();
    assert_eq!(pages.len(), 3);
    for (index, page_id) in pages.values().enumerate() {
        let page = document.get_object(*page_id).unwrap().as_dict().unwrap();
        let (_, media) = document
            .dereference(page.get(b"MediaBox").unwrap())
            .unwrap();
        let Object::Array(values) = media else {
            panic!("MediaBox is not an array");
        };
        let numbers: Vec<f64> = values
            .iter()
            .map(|value| value.as_float_f64().unwrap())
            .collect();
        let [expected] = [plan.page(plan.pages[index].edge).media_box_points()];
        assert!((numbers[2] - expected[2]).abs() < 0.5, "{numbers:?}");
        assert!((numbers[3] - expected[3]).abs() < 0.5, "{numbers:?}");
    }
}
