use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use tokio::sync::oneshot;

#[cfg(not(target_arch = "wasm32"))]
use crate::options::size_mm;

use crate::{
    backend::{Backend, BackendFuture, Capability, PrintJob, Printer},
    error::{ErrorKind, PdfExportError},
    options::{ExportOptions, HtmlOptions, PageSize, PdfSource, PrintOptions},
    platform,
};

const DEFAULT_BOUND: Duration = Duration::from_secs(30);

#[cfg(not(target_arch = "wasm32"))]
const CANCEL_ATTEMPT_BOUND: Duration = Duration::from_millis(1000);

#[derive(Clone)]
enum BackendHolder {
    Owned(Arc<dyn Backend>),
    Static(&'static dyn Backend),
}

impl BackendHolder {
    fn backend(&self) -> &dyn Backend {
        match self {
            BackendHolder::Owned(backend) => backend.as_ref(),
            BackendHolder::Static(backend) => *backend,
        }
    }
}

#[derive(Default)]
struct Gate {
    next_id: u64,
    waiting: Option<(u64, oneshot::Sender<PdfExportError>)>,
}

struct Shared {
    backend: BackendHolder,
    gate: Mutex<Gate>,
    bound: Mutex<Duration>,
}

impl Shared {
    fn backend(&self) -> &dyn Backend {
        self.backend.backend()
    }

    fn gate(&self) -> MutexGuard<'_, Gate> {
        self.gate.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn release(&self, generation: u64) {
        let mut gate = self.gate();
        if matches!(&gate.waiting, Some((id, _)) if *id == generation) {
            gate.waiting = None;
        }
    }
}

#[derive(Clone)]
pub struct PdfExport {
    shared: Arc<Shared>,
}

impl PdfExport {
    pub fn new(backend: impl Backend + 'static) -> Self {
        Self {
            shared: Arc::new(Shared {
                backend: BackendHolder::Owned(Arc::new(backend)),
                gate: Mutex::new(Gate::default()),
                bound: Mutex::new(DEFAULT_BOUND),
            }),
        }
    }

    pub fn with_default_backend() -> Self {
        Self {
            shared: Arc::new(Shared {
                backend: BackendHolder::Static(platform::default_backend()),
                gate: Mutex::new(Gate::default()),
                bound: Mutex::new(DEFAULT_BOUND),
            }),
        }
    }

    pub fn with_timeout(&mut self, bound: Duration) -> &mut Self {
        *self
            .shared
            .bound
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = bound;
        self
    }

    pub fn supports(&self, capability: Capability) -> bool {
        self.shared.backend().supports(capability)
    }

    pub async fn create_pdf(
        &self,
        source: &PdfSource,
        options: &ExportOptions,
    ) -> Result<Vec<u8>, PdfExportError> {
        check_source(source, options)?;
        let backend = self.shared.backend();
        self.operate(backend.create_pdf(source, options)).await
    }

    pub async fn save_pdf(
        &self,
        source: &PdfSource,
        options: &ExportOptions,
        path: &Path,
    ) -> Result<PathBuf, PdfExportError> {
        check_source(source, options)?;
        let backend = self.shared.backend();
        self.operate(backend.save_pdf(source, options, path)).await
    }

    pub async fn save_pdf_with_dialog(
        &self,
        source: &PdfSource,
        options: &ExportOptions,
        suggested_name: &str,
    ) -> Result<PathBuf, PdfExportError> {
        check_source(source, options)?;
        let backend = self.shared.backend();
        let operation: BackendFuture<'_, Result<PathBuf, PdfExportError>> = Box::pin(async move {
            let Some(path) = backend.pick_save_path(suggested_name).await? else {
                return Err(PdfExportError::new(ErrorKind::Cancelled));
            };
            backend.save_pdf(source, options, &path).await
        });
        self.operate(operation).await
    }

    pub async fn convert_html(
        &self,
        html: &str,
        options: &HtmlOptions,
    ) -> Result<Vec<u8>, PdfExportError> {
        if html.trim().is_empty() {
            return Err(PdfExportError::new(ErrorKind::InvalidArgument));
        }
        let backend = self.shared.backend();
        self.operate(backend.convert_html(html, options)).await
    }

    pub async fn print_pdf(
        &self,
        pdf: &[u8],
        options: &PrintOptions,
    ) -> Result<PrintJob, PdfExportError> {
        let copies = options.copies.unwrap_or(1);
        if !(1..=999).contains(&copies) {
            return Err(PdfExportError::new(ErrorKind::InvalidArgument));
        }
        let backend = self.shared.backend();
        self.operate(backend.print_pdf(pdf, options)).await
    }

    pub async fn list_printers(&self) -> Result<Vec<Printer>, PdfExportError> {
        let backend = self.shared.backend();
        self.operate(backend.list_printers()).await
    }

    pub async fn cancel(&self) -> Result<(), PdfExportError> {
        let waiting = {
            let mut gate = self.shared.gate();
            if gate.waiting.is_none() {
                return Err(PdfExportError::new(ErrorKind::InProgress));
            }
            gate.waiting.take()
        };
        if let Some((_, sender)) = waiting {
            let _ = sender.send(PdfExportError::new(ErrorKind::Cancelled));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = tokio::time::timeout(CANCEL_ATTEMPT_BOUND, self.shared.backend().cancel()).await;
        #[cfg(target_arch = "wasm32")]
        let _ = self.shared.backend().cancel().await;
        Ok(())
    }

    async fn operate<T>(
        &self,
        operation: impl Future<Output = Result<T, PdfExportError>>,
    ) -> Result<T, PdfExportError> {
        let (sender, mut receiver) = oneshot::channel();
        let generation = {
            let mut gate = self.shared.gate();
            if gate.waiting.is_some() {
                return Err(PdfExportError::new(ErrorKind::InProgress));
            }
            let generation = gate.next_id;
            gate.next_id += 1;
            gate.waiting = Some((generation, sender));
            generation
        };
        let mut operation = Box::pin(operation);
        #[cfg(not(target_arch = "wasm32"))]
        let bound = *self
            .shared
            .bound
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        #[cfg(not(target_arch = "wasm32"))]
        let settled = tokio::select! {
            biased;
            answer = &mut operation => Outcome::Answer(answer),
            Ok(error) = &mut receiver => Outcome::Cancelled(error),
            _ = tokio::time::sleep(bound) => Outcome::Expired,
        };
        #[cfg(target_arch = "wasm32")]
        let settled = tokio::select! {
            biased;
            answer = &mut operation => Outcome::Answer(answer),
            Ok(error) = &mut receiver => Outcome::Cancelled(error),
        };
        match settled {
            Outcome::Answer(answer) => {
                self.shared.release(generation);
                answer
            }
            Outcome::Cancelled(error) => {
                self.shared.release(generation);
                Err(error)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Outcome::Expired => {
                self.shared.release(generation);
                let _ = tokio::time::timeout(CANCEL_ATTEMPT_BOUND, self.shared.backend().cancel())
                    .await;
                Err(PdfExportError::new(ErrorKind::Timeout))
            }
        }
    }
}

impl Default for PdfExport {
    fn default() -> Self {
        Self::with_default_backend()
    }
}

enum Outcome<T> {
    Answer(Result<T, PdfExportError>),
    Cancelled(PdfExportError),
    #[cfg(not(target_arch = "wasm32"))]
    Expired,
}

fn check_source(source: &PdfSource, options: &ExportOptions) -> Result<(), PdfExportError> {
    if source.pages.is_empty() {
        return Err(PdfExportError::new(ErrorKind::InvalidArgument));
    }
    if let Some(PageSize::Custom {
        width_mm,
        height_mm,
    }) = options.page_size
    {
        let side = |mm: f64| mm.is_finite() && mm > 0.0;
        if !side(width_mm) || !side(height_mm) {
            return Err(PdfExportError::new(ErrorKind::InvalidArgument));
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
const FONT_SIZE_PT: f32 = 12.0;
#[cfg(not(target_arch = "wasm32"))]
const LEADING_PT: f32 = 16.8;
#[cfg(not(target_arch = "wasm32"))]
const MARGIN_MM: f32 = 15.0;

#[cfg(not(target_arch = "wasm32"))]
fn layout_document(
    source: &PdfSource,
    options: &ExportOptions,
    font: Option<&[u8]>,
) -> Result<printpdf::PdfDocument, PdfExportError> {
    let font = font.ok_or_else(|| PdfExportError::new(ErrorKind::FontNotFound))?;
    let parsed = printpdf::ParsedFont::from_bytes(font, 0, &mut Vec::new())
        .ok_or_else(|| PdfExportError::new(ErrorKind::FontInvalid))?;
    let title = options.title.as_deref().unwrap_or(&source.title);
    let mut document = printpdf::PdfDocument::new(title);
    let font_id = document.add_font(&parsed);
    let page_size = options.page_size.unwrap_or(PageSize::A4);
    let size = size_mm(&page_size);
    let width = printpdf::Mm(size.width_mm as f32);
    let height = printpdf::Mm(size.height_mm as f32);
    let left = printpdf::Pt::from(printpdf::Mm(MARGIN_MM));
    let first_baseline =
        printpdf::Pt::from(height).0 - printpdf::Pt::from(printpdf::Mm(MARGIN_MM)).0 - LEADING_PT;
    for page in &source.pages {
        let mut ops = vec![
            printpdf::Op::StartTextSection,
            printpdf::Op::SetFont {
                font: printpdf::PdfFontHandle::External(font_id.clone()),
                size: printpdf::Pt(FONT_SIZE_PT),
            },
        ];
        for (index, line) in page.lines.iter().enumerate() {
            ops.push(printpdf::Op::SetTextCursor {
                pos: printpdf::Point {
                    x: left,
                    y: printpdf::Pt(first_baseline - LEADING_PT * index as f32),
                },
            });
            ops.push(printpdf::Op::ShowText {
                items: vec![printpdf::TextItem::Text(line.clone())],
            });
        }
        ops.push(printpdf::Op::EndTextSection);
        document
            .pages
            .push(printpdf::PdfPage::new(width, height, ops));
    }
    Ok(document)
}

pub(crate) async fn build_pdf(
    source: &PdfSource,
    options: &ExportOptions,
    font: Option<&[u8]>,
) -> Result<Vec<u8>, PdfExportError> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (source, options, font);
        return Err(PdfExportError::new(ErrorKind::NotAvailable));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let document = layout_document(source, options, font)?;
        Ok(document.save(&printpdf::PdfSaveOptions::default(), &mut Vec::new()))
    }
}

pub(crate) fn write_pdf_to_writer(
    source: &PdfSource,
    options: &ExportOptions,
    font: Option<&[u8]>,
    writer: &mut dyn std::io::Write,
) -> Result<(), PdfExportError> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (source, options, font, writer);
        return Err(PdfExportError::new(ErrorKind::NotAvailable));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Write as _;
        let document = layout_document(source, options, font)?;
        let mut writer = RecordingWrite {
            inner: writer,
            error: None,
        };
        document.save_writer(
            &mut writer,
            &printpdf::PdfSaveOptions::default(),
            &mut Vec::new(),
        );
        let _ = writer.flush();
        match writer.error {
            Some(_) => Err(PdfExportError::new(ErrorKind::WriteFailed)),
            None => Ok(()),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct RecordingWrite<'a> {
    inner: &'a mut dyn std::io::Write,
    error: Option<std::io::Error>,
}

#[cfg(not(target_arch = "wasm32"))]
impl std::io::Write for RecordingWrite<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.inner.write(buf) {
            written @ Ok(_) => written,
            Err(error) => {
                self.error = Some(error);
                Err(std::io::Error::other("recorded"))
            }
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self.inner.flush() {
            flushed @ Ok(_) => flushed,
            Err(error) => {
                self.error = Some(error);
                Err(std::io::Error::other("recorded"))
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::fake::FakeBackend;
    use crate::options::PageText;

    const TEST_FONT: &[u8] = include_bytes!("../assets/export-test-font.ttf");

    fn one_page() -> PdfSource {
        PdfSource::text(
            "Report",
            vec!["Hello PDF".to_owned(), "second line".to_owned()],
        )
    }

    fn parse(bytes: &[u8]) -> printpdf::PdfDocument {
        printpdf::PdfDocument::parse(
            bytes,
            &printpdf::PdfParseOptions::default(),
            &mut Vec::new(),
        )
        .expect("the document parses back")
    }

    #[tokio::test]
    async fn build_pdf_writes_hello_pdf_bytes() {
        let bytes = build_pdf(&one_page(), &ExportOptions::default(), Some(TEST_FONT))
            .await
            .expect("the engine builds");
        assert!(bytes.starts_with(b"%PDF-"), "the bytes must be a PDF");
        let parsed = parse(&bytes);
        assert_eq!(parsed.page_count(), 1);
        let text = parsed.extract_text().concat().concat();
        assert!(
            text.contains("Hello PDF"),
            "the page must carry the text, got {text:?}"
        );
    }

    #[tokio::test]
    async fn build_pdf_lays_out_every_page() {
        let source = PdfSource {
            kind: Default::default(),
            title: "Two".to_owned(),
            pages: vec![
                PageText {
                    lines: vec!["one".to_owned()],
                },
                PageText {
                    lines: vec!["two".to_owned()],
                },
            ],
        };
        let bytes = build_pdf(&source, &ExportOptions::default(), Some(TEST_FONT))
            .await
            .expect("two pages build");
        assert_eq!(parse(&bytes).page_count(), 2);
    }

    #[tokio::test]
    async fn build_pdf_without_a_font_is_font_not_found() {
        let error = build_pdf(&one_page(), &ExportOptions::default(), None)
            .await
            .expect_err("font bytes are required");
        assert_eq!(error.kind(), ErrorKind::FontNotFound);
        assert_eq!(error.code(), "ERR_PDF_EXPORT_FONT_NOT_FOUND");
    }

    #[tokio::test]
    async fn build_pdf_with_unreadable_bytes_is_font_invalid() {
        let error = build_pdf(&one_page(), &ExportOptions::default(), Some(b"not a font"))
            .await
            .expect_err("garbage bytes must not parse");
        assert_eq!(error.kind(), ErrorKind::FontInvalid);
        assert_eq!(error.code(), "ERR_PDF_EXPORT_FONT_INVALID");
    }

    #[test]
    fn write_pdf_to_writer_streams_a_real_document() {
        let mut bytes = Vec::new();
        write_pdf_to_writer(
            &one_page(),
            &ExportOptions::default(),
            Some(TEST_FONT),
            &mut bytes,
        )
        .expect("a writer that accepts bytes receives the document");
        assert!(bytes.starts_with(b"%PDF-"));
    }

    struct DeadWriter;

    impl std::io::Write for DeadWriter {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("dead"))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::other("dead"))
        }
    }

    #[test]
    fn write_pdf_to_writer_reports_the_stream_failing() {
        let error = write_pdf_to_writer(
            &one_page(),
            &ExportOptions::default(),
            Some(TEST_FONT),
            &mut DeadWriter,
        )
        .expect_err("a dead stream is the write's failure");
        assert_eq!(error.kind(), ErrorKind::WriteFailed);
        assert_eq!(error.code(), "ERR_PDF_EXPORT_WRITE_FAILED");
    }

    fn no_pages() -> PdfSource {
        PdfSource {
            kind: Default::default(),
            title: "Empty".to_owned(),
            pages: Vec::new(),
        }
    }

    #[tokio::test]
    async fn build_pdf_answers_even_with_no_pages() {
        let bytes = build_pdf(&no_pages(), &ExportOptions::default(), Some(TEST_FONT))
            .await
            .expect("no pages is the front's argument to check, not the engine's");
        assert!(bytes.starts_with(b"%PDF-"));
    }

    #[tokio::test]
    async fn an_empty_source_is_an_invalid_argument() {
        let export = PdfExport::new(FakeBackend::new(&Capability::ALL));
        let empty = no_pages();
        let error = export
            .create_pdf(&empty, &ExportOptions::default())
            .await
            .expect_err("a document needs a page");
        assert_eq!(error.kind(), ErrorKind::InvalidArgument);
        assert_eq!(error.code(), "ERR_PDF_EXPORT_INVALID_ARGUMENT");
    }

    #[tokio::test]
    async fn a_page_of_zero_or_infinite_sides_is_an_invalid_argument() {
        let export = PdfExport::new(FakeBackend::new(&Capability::ALL));
        for page_size in [
            PageSize::Custom {
                width_mm: 0.0,
                height_mm: 297.0,
            },
            PageSize::Custom {
                width_mm: 210.0,
                height_mm: -1.0,
            },
            PageSize::Custom {
                width_mm: f64::NAN,
                height_mm: 297.0,
            },
            PageSize::Custom {
                width_mm: f64::INFINITY,
                height_mm: 297.0,
            },
        ] {
            let options = ExportOptions {
                page_size: Some(page_size),
                title: None,
                font: None,
            };
            let error = export
                .create_pdf(&one_page(), &options)
                .await
                .expect_err("a page needs positive, finite sides");
            assert_eq!(error.kind(), ErrorKind::InvalidArgument);
        }
    }

    #[tokio::test]
    async fn blank_html_is_an_invalid_argument() {
        let export = PdfExport::new(FakeBackend::new(&Capability::ALL));
        for html in ["", "   ", "\n\t "] {
            let error = export
                .convert_html(html, &HtmlOptions::default())
                .await
                .expect_err("blank html must not convert");
            assert_eq!(error.kind(), ErrorKind::InvalidArgument);
        }
    }

    #[tokio::test]
    async fn copies_out_of_range_are_an_invalid_argument() {
        let export = PdfExport::new(FakeBackend::new(&Capability::ALL));
        for copies in [0, 1000] {
            let options = PrintOptions {
                printer_name: None,
                job_name: None,
                copies: Some(copies),
            };
            let error = export
                .print_pdf(b"%PDF-1.7", &options)
                .await
                .expect_err("copies must stay in 1..=999");
            assert_eq!(error.kind(), ErrorKind::InvalidArgument);
        }
    }

    #[tokio::test]
    async fn an_invalid_argument_wins_over_the_one_operation_gate() {
        let export = PdfExport::new(FakeBackend::new(&Capability::ALL));
        let empty = no_pages();
        for _ in 0..2 {
            let error = export
                .create_pdf(&empty, &ExportOptions::default())
                .await
                .expect_err("validation first");
            assert_eq!(error.kind(), ErrorKind::InvalidArgument);
        }
    }

    #[tokio::test]
    async fn a_second_operation_is_in_progress_and_the_first_is_unaffected() {
        let fake = FakeBackend::new(&Capability::ALL);
        fake.set_delay(Duration::from_millis(200));
        let export = PdfExport::new(fake);
        let source = one_page();
        let options = ExportOptions::default();
        let (first, second) = tokio::join!(
            export.create_pdf(&source, &options),
            export.create_pdf(&source, &options)
        );
        let second = second.expect_err("one operation at a time");
        assert_eq!(second.kind(), ErrorKind::InProgress);
        assert_eq!(second.code(), "ERR_PDF_EXPORT_IN_PROGRESS");
        let bytes = first.expect("the first operation is unaffected");
        assert!(bytes.starts_with(b"%PDF-"));
    }

    #[tokio::test]
    async fn cancel_settles_the_operation_and_then_reports_in_progress() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let fake = FakeBackend::new(&Capability::ALL);
                fake.set_delay(Duration::from_secs(30));
                let export = PdfExport::new(fake.clone());
                let in_task = export.clone();
                let source = one_page();
                let options = ExportOptions::default();
                let running =
                    tokio::task::spawn_local(
                        async move { in_task.create_pdf(&source, &options).await },
                    );
                while !fake
                    .calls()
                    .iter()
                    .any(|call| matches!(call, crate::fake::FakeCall::CreatePdf { .. }))
                {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                export
                    .cancel()
                    .await
                    .expect("a cancel lands on a running operation");
                let cancelled = running
                    .await
                    .expect("the task joins")
                    .expect_err("the operation resolves cancelled");
                assert_eq!(cancelled.kind(), ErrorKind::Cancelled);
                assert_eq!(cancelled.code(), "ERR_PDF_EXPORT_CANCELLED");
                let none = export.cancel().await.expect_err("nothing runs any more");
                assert_eq!(none.kind(), ErrorKind::InProgress);
                assert!(
                    fake.calls()
                        .iter()
                        .any(|call| matches!(call, crate::fake::FakeCall::Cancel))
                );
            })
            .await;
    }

    #[tokio::test]
    async fn the_bound_expires_the_operation_and_the_gate_reopens() {
        let fake = FakeBackend::new(&Capability::ALL);
        fake.set_delay(Duration::from_secs(30));
        let mut export = PdfExport::new(fake.clone());
        export.with_timeout(Duration::from_millis(50));
        let started = Instant::now();
        let error = export
            .create_pdf(&one_page(), &ExportOptions::default())
            .await
            .expect_err("the bound expires the call");
        assert_eq!(error.kind(), ErrorKind::Timeout);
        assert_eq!(error.code(), "ERR_PDF_EXPORT_TIMEOUT");
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the call resolves at its bound, not at the backend's"
        );
        assert!(
            fake.calls()
                .iter()
                .any(|call| matches!(call, crate::fake::FakeCall::Cancel)),
            "a cancel is attempted on the backend"
        );
        fake.set_delay(Duration::ZERO);
        let bytes = export
            .create_pdf(&one_page(), &ExportOptions::default())
            .await
            .expect("the next operation runs");
        assert!(bytes.starts_with(b"%PDF-"));
    }

    #[tokio::test]
    async fn a_cancelled_dialog_resolves_cancelled_and_a_picked_path_saves() {
        let fake = FakeBackend::new(&Capability::ALL);
        fake.queue_pick(Ok(None));
        let export = PdfExport::new(fake.clone());
        let error = export
            .save_pdf_with_dialog(&one_page(), &ExportOptions::default(), "report.pdf")
            .await
            .expect_err("a cancelled dialog is a cancelled operation");
        assert_eq!(error.kind(), ErrorKind::Cancelled);

        fake.queue_pick(Ok(Some(PathBuf::from("/tmp/report.pdf"))));
        let saved = export
            .save_pdf_with_dialog(&one_page(), &ExportOptions::default(), "report.pdf")
            .await
            .expect("the picked path is written");
        assert_eq!(saved, PathBuf::from("/tmp/report.pdf"));
    }

    struct HangingCancel(FakeBackend);

    impl Backend for HangingCancel {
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
            self.0.pick_save_path(suggested_name)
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
            Box::pin(std::future::pending())
        }
    }

    #[tokio::test]
    async fn a_hanging_backend_cancel_does_not_hold_the_cancel_answer() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let fake = FakeBackend::new(&Capability::ALL);
                fake.set_delay(Duration::from_secs(30));
                let export = PdfExport::new(HangingCancel(fake.clone()));
                let in_task = export.clone();
                let source = one_page();
                let options = ExportOptions::default();
                let running =
                    tokio::task::spawn_local(
                        async move { in_task.create_pdf(&source, &options).await },
                    );
                while !fake
                    .calls()
                    .iter()
                    .any(|call| matches!(call, crate::fake::FakeCall::CreatePdf { .. }))
                {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                tokio::time::timeout(Duration::from_secs(3), export.cancel())
                    .await
                    .expect("the cancel attempt must never hold the caller's answer")
                    .expect("a cancel that settled its operation resolves Ok");
                let cancelled = running
                    .await
                    .expect("the task joins")
                    .expect_err("the operation settles cancelled, not held");
                assert_eq!(cancelled.kind(), ErrorKind::Cancelled);
            })
            .await;
    }

    #[tokio::test]
    async fn a_hanging_backend_cancel_does_not_hold_the_timeout_answer() {
        let fake = FakeBackend::new(&Capability::ALL);
        fake.set_delay(Duration::from_secs(30));
        let mut export = PdfExport::new(HangingCancel(fake));
        export.with_timeout(Duration::from_millis(50));
        let error = tokio::time::timeout(
            Duration::from_secs(5),
            export.create_pdf(&one_page(), &ExportOptions::default()),
        )
        .await
        .expect("the cancel attempt must never hold the caller's answer")
        .expect_err("the bound expires the call");
        assert_eq!(error.kind(), ErrorKind::Timeout);
    }
}
