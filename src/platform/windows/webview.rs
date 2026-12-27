use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY, CreateCoreWebView2EnvironmentWithOptions,
        ICoreWebView2_3, ICoreWebView2_7, ICoreWebView2Controller, ICoreWebView2Environment6,
        ICoreWebView2EnvironmentOptions,
    },
    NavigationCompletedEventHandler, PrintToPdfCompletedHandler,
};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, MSG, PM_REMOVE,
            PeekMessageW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE,
        },
    },
    core::{BOOL, Error as WindowsError, HSTRING, Interface, PCWSTR, w},
};

use crate::{
    error::{ErrorKind, PdfExportError},
    platform::html::{PAGE_HEIGHT_PT, PAGE_WIDTH_PT, Page, with_base},
};

const POINTS_PER_INCH: f64 = 72.0;
const HOST: &str = "nsh-pdf-export.invalid";
const PAGE_FILE: &str = "page.html";
static NEXT: AtomicU64 = AtomicU64::new(1);

struct Apartment;

impl Apartment {
    fn enter() -> Result<Self, PdfExportError> {
        // SAFETY: initializes COM for this thread, balanced by Drop.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(backend)?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: balances the CoInitializeEx above on the same thread.
        unsafe { CoUninitialize() };
    }
}

struct Window(HWND);

impl Window {
    fn message_only() -> Result<Self, PdfExportError> {
        // SAFETY: a system window class and no borrowed pointers.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR::null(),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .map(Self)
        .map_err(backend)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the window was created on this thread.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Controller(ICoreWebView2Controller);

impl Drop for Controller {
    fn drop(&mut self) {
        // SAFETY: the controller belongs to this thread.
        let _ = unsafe { self.0.Close() };
    }
}

fn wait<T>(deadline: Instant, receiver: &mpsc::Receiver<T>) -> Result<T, PdfExportError> {
    let mut message = MSG::default();
    loop {
        match receiver.try_recv() {
            Ok(value) => return Ok(value),
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err(PdfExportError::new(ErrorKind::Backend));
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if Instant::now() >= deadline {
            return Err(PdfExportError::new(ErrorKind::Timeout));
        }
        // SAFETY: a plain message pump over a local MSG.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(super) fn convert(page: Page, bound: Duration) -> Result<Vec<u8>, PdfExportError> {
    let deadline = Instant::now() + bound;
    let _apartment = Apartment::enter()?;
    let window = Window::message_only()?;
    let folder = Folder(std::env::temp_dir().join(format!(
        "nsh-pdf-export-html-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let failed_write = |_| PdfExportError::new(ErrorKind::WriteFailed);
    std::fs::create_dir_all(&folder.0).map_err(failed_write)?;
    let source = folder.0.join(PAGE_FILE);
    let html = with_base(&page.html, page.base_url.as_deref());
    std::fs::write(&source, format!("\u{feff}{html}")).map_err(failed_write)?;
    let output = folder.0.join("page.pdf");
    render(&page, window.0, &folder.0, &output, deadline)?;
    std::fs::read(&output).map_err(|_| PdfExportError::new(ErrorKind::Backend))
}

fn render(
    page: &Page,
    window: HWND,
    folder: &Path,
    output: &Path,
    deadline: Instant,
) -> Result<(), PdfExportError> {
    let data = std::env::temp_dir().join("nsh-pdf-export-webview2");
    let data = HSTRING::from(data.as_os_str());

    let (sender, receiver) = mpsc::channel();
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |result, environment| {
            let _ = sender.send(result.map(|()| environment));
            Ok(())
        },
    ));
    let missing = |error: WindowsError| {
        PdfExportError::with_status(ErrorKind::NotAvailable, i64::from(error.code().0))
    };
    // SAFETY: the strings outlive the call and the handler is a live COM object.
    unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &data,
            None::<&ICoreWebView2EnvironmentOptions>,
            &handler,
        )
    }
    .map_err(missing)?;
    let environment = wait(deadline, &receiver)?
        .map_err(missing)?
        .ok_or_else(|| PdfExportError::new(ErrorKind::NotAvailable))?;

    let (sender, receiver) = mpsc::channel();
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |result, controller| {
            let _ = sender.send(result.map(|()| controller));
            Ok(())
        },
    ));
    // SAFETY: the window belongs to this thread.
    unsafe { environment.CreateCoreWebView2Controller(window, &handler) }.map_err(backend)?;
    let controller = Controller(
        wait(deadline, &receiver)?
            .map_err(backend)?
            .ok_or_else(|| PdfExportError::new(ErrorKind::Backend))?,
    );

    let (sender, receiver) = mpsc::channel();
    let handler = NavigationCompletedEventHandler::create(Box::new(move |_view, arguments| {
        let mut succeeded = BOOL::default();
        if let Some(arguments) = arguments {
            // SAFETY: writes to a local BOOL.
            unsafe { arguments.IsSuccess(&mut succeeded)? };
        }
        let _ = sender.send(succeeded.as_bool());
        Ok(())
    }));
    // SAFETY: COM calls on the thread that made the controller, with live arguments.
    let view = unsafe {
        let view = controller.0.CoreWebView2().map_err(backend)?;
        view.Settings()
            .and_then(|settings| settings.SetIsScriptEnabled(false))
            .map_err(backend)?;
        let mut token = 0;
        view.add_NavigationCompleted(&handler, &mut token)
            .map_err(backend)?;
        // why: a page opened from file:// may read local files and network shares, an https page may not.
        view.cast::<ICoreWebView2_3>()
            .and_then(|view| {
                view.SetVirtualHostNameToFolderMapping(
                    &HSTRING::from(HOST),
                    &HSTRING::from(folder.as_os_str()),
                    COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY,
                )
            })
            .map_err(backend)?;
        view.Navigate(&HSTRING::from(format!("https://{HOST}/{PAGE_FILE}")))
            .map_err(backend)?;
        view
    };
    if !wait(deadline, &receiver)? {
        return Err(PdfExportError::new(ErrorKind::Backend));
    }

    let (sender, receiver) = mpsc::channel();
    let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, succeeded| {
        let _ = sender.send(result.map(|()| succeeded));
        Ok(())
    }));
    let margin = page.margin_pt / POINTS_PER_INCH;
    // SAFETY: COM calls on the thread that made the controller, with live arguments.
    unsafe {
        let settings = environment
            .cast::<ICoreWebView2Environment6>()
            .and_then(|environment| environment.CreatePrintSettings())
            .map_err(backend)?;
        settings
            .SetPageWidth(PAGE_WIDTH_PT / POINTS_PER_INCH)
            .and_then(|()| settings.SetPageHeight(PAGE_HEIGHT_PT / POINTS_PER_INCH))
            .and_then(|()| settings.SetMarginTop(margin))
            .and_then(|()| settings.SetMarginBottom(margin))
            .and_then(|()| settings.SetMarginLeft(margin))
            .and_then(|()| settings.SetMarginRight(margin))
            .and_then(|()| settings.SetShouldPrintBackgrounds(true))
            .and_then(|()| settings.SetShouldPrintHeaderAndFooter(false))
            .map_err(backend)?;
        view.cast::<ICoreWebView2_7>()
            .and_then(|view| {
                view.PrintToPdf(&HSTRING::from(output.as_os_str()), &settings, &handler)
            })
            .map_err(backend)?;
    }
    if !wait(deadline, &receiver)?.map_err(backend)? {
        return Err(PdfExportError::new(ErrorKind::Backend));
    }
    Ok(())
}

fn backend(error: WindowsError) -> PdfExportError {
    PdfExportError::with_status(ErrorKind::Backend, i64::from(error.code().0))
}
