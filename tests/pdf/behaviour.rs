use std::{
    path::{Path, PathBuf},
    task::{Context, Poll, Waker},
    time::Duration,
};

use nsh_pdf_export::{
    Backend, BackendFuture, Capability, ExportOptions, FakeBackend, HtmlOptions, PdfExport,
    PdfExportError, PdfSource, PrintJob, PrintOptions, Printer, platform::web::WebBackend,
};

use crate::support::{Scratch, create, pages, run};

fn hello() -> PdfSource {
    pages(&[vec![String::from("Hello PDF")]])
}

#[test]
fn text_no_font_can_draw_is_refused() {
    let error = create(&pages(&[vec![String::from("ok \u{10fffd}")]]))
        .expect_err("a character without a glyph must not vanish");
    assert_eq!(error.code(), "ERR_PDF_EXPORT_GLYPH_MISSING");
}

#[test]
fn a_failed_save_keeps_the_old_file() {
    let scratch = Scratch::new("atomic");
    let path = scratch.join("report.pdf");
    let export = PdfExport::with_default_backend();
    run(export.save_pdf(&hello(), &ExportOptions::default(), &path)).unwrap();
    let before = std::fs::read(&path).unwrap();
    let broken = ExportOptions {
        font: Some(b"not a font".to_vec()),
        ..ExportOptions::default()
    };
    run(export.save_pdf(&hello(), &broken, &path)).expect_err("the font is unreadable");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "the old document survives"
    );
    let entries = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
    assert_eq!(entries, 1, "no temporary file is left behind");
}

struct SlowDialog(FakeBackend);

impl Backend for SlowDialog {
    fn supports(&self, capability: Capability) -> bool {
        self.0.supports(capability)
    }

    fn create_pdf(
        &self,
        source: &PdfSource,
        options: &ExportOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>> {
        self.0.create_pdf(source, options)
    }

    fn save_pdf(
        &self,
        source: &PdfSource,
        options: &ExportOptions,
        path: &Path,
    ) -> BackendFuture<'_, Result<PathBuf, PdfExportError>> {
        self.0.save_pdf(source, options, path)
    }

    fn pick_save_path(
        &self,
        suggested_name: &str,
    ) -> BackendFuture<'_, Result<Option<PathBuf>, PdfExportError>> {
        let answer = self.0.pick_save_path(suggested_name);
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(400)).await;
            answer.await
        })
    }

    fn convert_html(
        &self,
        html: &str,
        options: &HtmlOptions,
    ) -> BackendFuture<'_, Result<Vec<u8>, PdfExportError>> {
        self.0.convert_html(html, options)
    }

    fn print_pdf(
        &self,
        pdf: &[u8],
        options: &PrintOptions,
    ) -> BackendFuture<'_, Result<PrintJob, PdfExportError>> {
        self.0.print_pdf(pdf, options)
    }

    fn list_printers(&self) -> BackendFuture<'_, Result<Vec<Printer>, PdfExportError>> {
        self.0.list_printers()
    }

    fn cancel(&self) -> BackendFuture<'_, Result<(), PdfExportError>> {
        self.0.cancel()
    }
}

#[test]
fn the_time_the_user_spends_in_the_save_dialog_is_not_bounded() {
    let fake = FakeBackend::new(&Capability::ALL);
    let mut export = PdfExport::new(SlowDialog(fake));
    export.with_timeout(Duration::from_millis(50));
    let saved = run(export.save_pdf_with_dialog(&hello(), &ExportOptions::default(), "a.pdf"))
        .expect("a slow user is not a timeout");
    assert_eq!(saved, PathBuf::from("a.pdf"));
}

#[test]
fn creating_works_without_a_tokio_runtime() {
    let export = PdfExport::with_default_backend();
    let source = hello();
    let options = ExportOptions::default();
    let mut future = std::pin::pin!(export.create_pdf(&source, &options));
    let mut context = Context::from_waker(Waker::noop());
    let bytes = loop {
        match std::future::Future::poll(future.as_mut(), &mut context) {
            Poll::Ready(answer) => break answer.unwrap(),
            Poll::Pending => std::thread::sleep(Duration::from_millis(1)),
        }
    };
    assert!(bytes.starts_with(b"%PDF-"));
}

#[test]
fn the_web_backend_creates_a_pdf() {
    let bytes = run(WebBackend::new().create_pdf(&hello(), &ExportOptions::default()))
        .expect("web creation works");
    assert!(bytes.starts_with(b"%PDF-"));
}

#[test]
fn the_bundled_font_ships_with_its_licence() {
    let licence = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/LICENSE-Roboto.txt"),
    )
    .expect("the licence travels with the font");
    assert!(licence.contains("Apache License"));
}
