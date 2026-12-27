use std::{future::Future, time::Duration};

use crate::error::{ErrorKind, PdfExportError};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn sleep(duration: Duration) {
    if duration.is_zero() {
        return;
    }
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let (sender, receiver) = tokio::sync::oneshot::channel::<()>();
    let started = std::thread::Builder::new().spawn(move || {
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = stopped.recv_timeout(duration) {
            let _ = sender.send(());
        }
    });
    if started.is_ok() {
        let _ = receiver.await;
    }
    drop(stop);
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn sleep(duration: Duration) {
    let milliseconds = i32::try_from(duration.as_millis()).unwrap_or(i32::MAX);
    let timer = js_sys::Promise::new(&mut |resolve, _reject| {
        if let Some(window) = web_sys::window() {
            let _ = window
                .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, milliseconds);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(timer).await;
}

pub(crate) async fn bounded<T>(
    bound: Duration,
    work: impl Future<Output = T>,
) -> Result<T, PdfExportError> {
    tokio::select! {
        biased;
        answer = work => Ok(answer),
        () = sleep(bound) => Err(PdfExportError::new(ErrorKind::Timeout)),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, PdfExportError> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("nsh-pdf-export".to_owned())
        .spawn(move || {
            let _ = sender.send(work());
        })
        .map_err(|_| PdfExportError::new(ErrorKind::Backend))?;
    receiver
        .await
        .map_err(|_| PdfExportError::new(ErrorKind::Backend))
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn blocking<T>(work: impl FnOnce() -> T) -> Result<T, PdfExportError> {
    Ok(work())
}
