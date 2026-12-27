use std::{
    path::Path,
    sync::atomic::{AtomicI64, Ordering},
    time::Duration,
};

use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Blob, BlobPropertyBag, Document, HtmlAnchorElement, HtmlIFrameElement, Url};

use crate::{
    backend::PrintJob,
    error::{ErrorKind, PdfExportError},
    task,
};

const FRAME_ID: &str = "nsh-pdf-export-print-frame";
const LOAD_BOUND: Duration = Duration::from_secs(30);
const DOWNLOAD_GRACE_MS: i32 = 60_000;

static NEXT: AtomicI64 = AtomicI64::new(1);

fn backend(_: JsValue) -> PdfExportError {
    PdfExportError::new(ErrorKind::Backend)
}

fn document() -> Result<Document, PdfExportError> {
    web_sys::window()
        .and_then(|window| window.document())
        .ok_or_else(|| PdfExportError::new(ErrorKind::NotAvailable))
}

fn object_url(bytes: &[u8]) -> Result<String, PdfExportError> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let kind = BlobPropertyBag::new();
    kind.set_type("application/pdf");
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &kind).map_err(backend)?;
    Url::create_object_url_with_blob(&blob).map_err(backend)
}

pub(super) fn download(bytes: &[u8], path: &Path) -> Result<(), PdfExportError> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("document.pdf");
    let document = document()?;
    let body = document
        .body()
        .ok_or_else(|| PdfExportError::new(ErrorKind::NotAvailable))?;
    let link: HtmlAnchorElement = document
        .create_element("a")
        .map_err(backend)?
        .dyn_into()
        .map_err(|_| PdfExportError::new(ErrorKind::Backend))?;
    let url = object_url(bytes)?;
    link.set_href(&url);
    link.set_download(name);
    body.append_child(&link).map_err(backend)?;
    link.click();
    link.remove();
    if let Some(window) = web_sys::window() {
        let revoke = Closure::once_into_js(move || {
            let _ = Url::revoke_object_url(&url);
        });
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
            revoke.unchecked_ref(),
            DOWNLOAD_GRACE_MS,
        );
    }
    Ok(())
}

pub(super) async fn print(pdf: &[u8]) -> Result<PrintJob, PdfExportError> {
    if pdf.is_empty() {
        return Err(PdfExportError::new(ErrorKind::InvalidArgument));
    }
    let document = document()?;
    let body = document
        .body()
        .ok_or_else(|| PdfExportError::new(ErrorKind::NotAvailable))?;
    if let Some(previous) = document.get_element_by_id(FRAME_ID) {
        if let Some(url) = previous.get_attribute("src") {
            let _ = Url::revoke_object_url(&url);
        }
        previous.remove();
    }
    let frame: HtmlIFrameElement = document
        .create_element("iframe")
        .map_err(backend)?
        .dyn_into()
        .map_err(|_| PdfExportError::new(ErrorKind::Backend))?;
    frame.set_id(FRAME_ID);
    frame
        .set_attribute(
            "style",
            "position:fixed;width:0;height:0;border:0;visibility:hidden",
        )
        .map_err(backend)?;
    let url = object_url(pdf)?;
    let loaded = js_sys::Promise::new(&mut |resolve, reject| {
        frame.set_onload(Some(&resolve));
        frame.set_onerror(Some(&reject));
    });
    frame.set_src(&url);
    body.append_child(&frame).map_err(backend)?;
    task::bounded(LOAD_BOUND, wasm_bindgen_futures::JsFuture::from(loaded))
        .await?
        .map_err(backend)?;
    let window = frame
        .content_window()
        .ok_or_else(|| PdfExportError::new(ErrorKind::PrintFailed))?;
    let _ = window.focus();
    window
        .print()
        .map_err(|_| PdfExportError::new(ErrorKind::PrintFailed))?;
    Ok(PrintJob {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
    })
}
