use nsh_pdf_export::{ErrorKind, PdfExport, PrintOptions};

use crate::support::{create, pages, run};

#[test]
#[ignore = "needs a CUPS queue named nshtest that writes to NSH_PRINT_OUT"]
fn a_job_reaches_the_queue() {
    let out = std::env::var("NSH_PRINT_OUT").unwrap();
    let export = PdfExport::with_default_backend();
    let printers = run(export.list_printers()).unwrap();
    assert!(printers.iter().any(|p| p.name == "nshtest"), "{printers:?}");
    let pdf = create(&pages(&[vec![String::from("on paper")]])).unwrap();
    let options = PrintOptions {
        printer_name: Some(String::from("nshtest")),
        job_name: Some(String::from("nsh job")),
        copies: None,
    };
    let job = run(export.print_pdf(&pdf, &options)).unwrap();
    assert!(job.id > 0);
    let mut arrived = Vec::new();
    for _ in 0..200 {
        arrived = std::fs::read(&out).unwrap_or_default();
        if arrived.len() >= pdf.len() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(arrived, pdf, "the raw queue writes the document it got");
}

#[test]
#[ignore = "needs CUPS_SERVER to point at nothing"]
fn an_unreachable_cups_server_is_an_error_not_an_empty_list() {
    assert!(std::env::var("CUPS_SERVER").is_ok());
    let error = run(PdfExport::with_default_backend().list_printers())
        .expect_err("no server is not the same as no printers");
    assert_eq!(error.kind(), ErrorKind::Backend);
}
