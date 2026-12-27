use nsh_pdf_export::{PdfExport, PrintOptions};

use crate::support::{create, pages, read, run};

#[test]
#[ignore = "needs a printer named nshtest whose port is the file NSH_PRINT_OUT"]
fn printing_renders_the_pages_through_the_driver() {
    let out = std::path::PathBuf::from(std::env::var("NSH_PRINT_OUT").unwrap());
    let export = PdfExport::with_default_backend();
    let printers = run(export.list_printers()).unwrap();
    assert!(printers.iter().any(|p| p.name == "nshtest"), "{printers:?}");
    let pdf = create(&pages(&[
        vec![String::from("first page")],
        vec![String::from("second page")],
    ]))
    .unwrap();
    let _ = std::fs::remove_file(&out);
    let options = PrintOptions {
        printer_name: Some(String::from("nshtest")),
        job_name: Some(String::from("nsh job")),
        copies: Some(2),
    };
    run(export.print_pdf(&pdf, &options)).unwrap();
    let mut previous = 0;
    for _ in 0..600 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let size = std::fs::metadata(&out).map_or(0, |m| m.len());
        if size > 0 && size == previous {
            break;
        }
        previous = size;
    }
    let printed = std::fs::read(&out).expect("the driver wrote its output file");
    assert_ne!(
        printed, pdf,
        "the driver got drawn pages, not the PDF bytes"
    );
    let rendered = read(&out);
    assert_eq!(rendered.pages.len(), 4, "two pages, two copies");
}
