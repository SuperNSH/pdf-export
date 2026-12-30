use std::{
    sync::atomic::{AtomicI64, Ordering},
    time::Duration,
};

use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{
    Blob, BlobPropertyBag, Document, FileSystemFileHandle, FileSystemHandle,
    FileSystemWritableFileStream, HtmlAnchorElement, HtmlIFrameElement, Url, WritableStream,
};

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

fn write_failed() -> PdfExportError {
    PdfExportError::new(ErrorKind::WriteFailed)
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

pub(super) fn download(bytes: &[u8], name: &str) -> Result<(), PdfExportError> {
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

fn dom_error_name(error: &JsValue) -> Option<String> {
    js_sys::Reflect::get(error, &JsValue::from_str("name"))
        .ok()
        .and_then(|name| name.as_string())
}

fn is_abort(error: &JsValue) -> bool {
    dom_error_name(error).as_deref() == Some("AbortError")
}

fn picker_function(window: &web_sys::Window) -> Option<js_sys::Function> {
    if !window.is_secure_context() {
        return None;
    }
    js_sys::Reflect::get(window.as_ref(), &JsValue::from_str("showSaveFilePicker"))
        .ok()
        .and_then(|value| value.dyn_into::<js_sys::Function>().ok())
}

fn picker_options(suggested_name: &str) -> Result<JsValue, PdfExportError> {
    let options = js_sys::Object::new();
    js_sys::Reflect::set(
        &options,
        &JsValue::from_str("suggestedName"),
        &JsValue::from_str(suggested_name),
    )
    .map_err(backend)?;
    let accept = js_sys::Object::new();
    let extensions = js_sys::Array::of1(&JsValue::from_str(".pdf"));
    js_sys::Reflect::set(&accept, &JsValue::from_str("application/pdf"), &extensions)
        .map_err(backend)?;
    let entry = js_sys::Object::new();
    js_sys::Reflect::set(
        &entry,
        &JsValue::from_str("description"),
        &JsValue::from_str("PDF document"),
    )
    .map_err(backend)?;
    js_sys::Reflect::set(&entry, &JsValue::from_str("accept"), &accept).map_err(backend)?;
    let types = js_sys::Array::of1(&entry);
    js_sys::Reflect::set(&options, &JsValue::from_str("types"), &types).map_err(backend)?;
    Ok(options.into())
}

pub(super) async fn pick_save_file(
    suggested_name: &str,
) -> Result<Option<FileSystemFileHandle>, PdfExportError> {
    let Some(window) = web_sys::window() else {
        return Ok(None);
    };
    let Some(picker) = picker_function(&window) else {
        return Ok(None);
    };
    let options = picker_options(suggested_name)?;
    let answer: JsValue = match picker.call1(window.as_ref(), &options) {
        Ok(value) => value,
        Err(error) if is_abort(&error) => {
            return Err(PdfExportError::new(ErrorKind::Cancelled));
        }
        Err(_) => return Ok(None),
    };
    let promise = answer
        .dyn_into::<js_sys::Promise>()
        .map_err(|_| PdfExportError::new(ErrorKind::Backend))?;
    match wasm_bindgen_futures::JsFuture::from(promise).await {
        Ok(value) => value
            .dyn_into::<FileSystemFileHandle>()
            .map(Some)
            .map_err(|_| PdfExportError::new(ErrorKind::Backend)),
        Err(error) if is_abort(&error) => Err(PdfExportError::new(ErrorKind::Cancelled)),
        Err(_) => Ok(None),
    }
}

pub(super) async fn write_save_file(
    handle: FileSystemFileHandle,
    bytes: &[u8],
) -> Result<String, PdfExportError> {
    let name = handle.unchecked_ref::<FileSystemHandle>().name();
    let stream = wasm_bindgen_futures::JsFuture::from(handle.create_writable())
        .await
        .map_err(|_| write_failed())?;
    let stream: FileSystemWritableFileStream = stream.dyn_into().map_err(|_| write_failed())?;
    let written = stream
        .write_with_js_u8_array(&js_sys::Uint8Array::from(bytes))
        .map_err(|_| write_failed())?;
    if wasm_bindgen_futures::JsFuture::from(written).await.is_err() {
        let _ = stream.unchecked_ref::<WritableStream>().abort();
        return Err(write_failed());
    }
    if wasm_bindgen_futures::JsFuture::from(stream.unchecked_ref::<WritableStream>().close())
        .await
        .is_err()
    {
        return Err(write_failed());
    }
    Ok(name)
}

pub(super) async fn print(pdf: &[u8]) -> Result<PrintJob, PdfExportError> {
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
    let failure =
        match task::bounded(LOAD_BOUND, wasm_bindgen_futures::JsFuture::from(loaded)).await {
            Ok(Ok(_)) => None,
            Ok(Err(_)) => Some(ErrorKind::Backend),
            Err(error) => Some(error.kind()),
        };
    if let Some(kind) = failure {
        frame.remove();
        let _ = Url::revoke_object_url(&url);
        return Err(PdfExportError::new(kind));
    }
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
