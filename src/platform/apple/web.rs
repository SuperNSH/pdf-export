use std::{
    cell::RefCell,
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use dispatch2::DispatchQueue;
#[cfg(target_os = "macos")]
use objc2_app_kit::NSView as View;
#[cfg(target_os = "ios")]
use objc2_ui_kit::UIView as View;

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyClass, AnyObject},
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSError, NSObject, NSObjectProtocol, NSString, NSURL};
use tokio::sync::oneshot;

use crate::{
    error::{ErrorKind, PdfExportError},
    platform::html::{PAGE_HEIGHT_PT, PAGE_WIDTH_PT, Page},
    task,
};

#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

const CALL_BOUND: Duration = Duration::from_secs(60);

type Answer = Result<Vec<u8>, PdfExportError>;

struct Job {
    view: Retained<View>,
    _delegate: Retained<Navigation>,
    margin: f64,
    sender: oneshot::Sender<Answer>,
    #[cfg(target_os = "macos")]
    printing: Option<macos::Printing>,
}

thread_local! {
    static JOBS: RefCell<HashMap<u64, Job>> = RefCell::new(HashMap::new());
}

static NEXT: AtomicU64 = AtomicU64::new(1);

struct Abandon(u64);

impl Drop for Abandon {
    fn drop(&mut self) {
        let id = self.0;
        DispatchQueue::main().exec_async(move || abandon(id));
    }
}

pub(super) async fn convert(page: Page) -> Answer {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (sender, receiver) = oneshot::channel();
    let _abandon = Abandon(id);
    DispatchQueue::main().exec_async(move || start(id, page, sender));
    task::bounded(CALL_BOUND, receiver)
        .await?
        .unwrap_or_else(|_| Err(PdfExportError::new(ErrorKind::Backend)))
}

fn start(id: u64, page: Page, sender: oneshot::Sender<Answer>) {
    let Some(mtm) = MainThreadMarker::new() else {
        let _ = sender.send(Err(PdfExportError::new(ErrorKind::Backend)));
        return;
    };
    let base = match page.base_url.as_deref() {
        None => None,
        Some(text) => match NSURL::URLWithString(&NSString::from_str(text)) {
            Some(url) => Some(url),
            None => {
                let _ = sender.send(Err(PdfExportError::new(ErrorKind::InvalidArgument)));
                return;
            }
        },
    };
    let frame = CGRect::new(
        CGPoint::new(0.0, 0.0),
        CGSize::new(
            PAGE_WIDTH_PT - 2.0 * page.margin_pt,
            PAGE_HEIGHT_PT - 2.0 * page.margin_pt,
        ),
    );
    let Some(view) = web_view(mtm, frame) else {
        let _ = sender.send(Err(PdfExportError::new(ErrorKind::NotAvailable)));
        return;
    };
    let delegate = Navigation::new(mtm, id);
    // SAFETY: WKWebView's setter; the delegate is kept in the job for as long as the view.
    let _: () = unsafe { msg_send![&view, setNavigationDelegate: &*delegate] };
    #[cfg(target_os = "ios")]
    if let Some(window) = nsh_platform_ios::presenting_controller(mtm)
        .and_then(|controller| controller.view())
        .and_then(|shown| shown.window())
    {
        window.insertSubview_atIndex(&view, 0);
    }
    JOBS.with_borrow_mut(|jobs| {
        jobs.insert(
            id,
            Job {
                view: view.clone(),
                _delegate: delegate,
                margin: page.margin_pt,
                sender,
                #[cfg(target_os = "macos")]
                printing: None,
            },
        );
    });
    let html = NSString::from_str(&page.html);
    // SAFETY: WKWebView's method, with the argument types it declares.
    let _: Option<Retained<NSObject>> =
        unsafe { msg_send![&view, loadHTMLString: &*html, baseURL: base.as_deref()] };
}

fn web_view(_mtm: MainThreadMarker, frame: CGRect) -> Option<Retained<View>> {
    let configuration_class = AnyClass::get(c"WKWebViewConfiguration")?;
    let view_class = AnyClass::get(c"WKWebView")?;
    // SAFETY: WebKit's documented selectors, sent on the main thread.
    unsafe {
        let configuration: Retained<NSObject> = msg_send![configuration_class, new];
        let preferences: Retained<NSObject> = msg_send![&configuration, defaultWebpagePreferences];
        let _: () = msg_send![&preferences, setAllowsContentJavaScript: false];
        let allocated: Allocated<View> = msg_send![view_class, alloc];
        Some(msg_send![allocated, initWithFrame: frame, configuration: &*configuration])
    }
}

fn later(work: impl FnOnce() + Send + 'static) {
    DispatchQueue::main().exec_async(work);
}

fn loaded(id: u64) {
    let found = JOBS.with_borrow(|jobs| jobs.get(&id).map(|job| (job.view.clone(), job.margin)));
    let Some((view, margin)) = found else {
        return;
    };
    #[cfg(target_os = "ios")]
    answer(id, ios::render(&view, margin));
    #[cfg(target_os = "macos")]
    macos::print(id, &view, margin);
}

fn answer(id: u64, answer: Answer) {
    if let Some(job) = JOBS.with_borrow_mut(|jobs| jobs.remove(&id)) {
        #[cfg(target_os = "ios")]
        job.view.removeFromSuperview();
        let _ = job.sender.send(answer);
    }
}

fn failed(id: u64) {
    answer(id, Err(PdfExportError::new(ErrorKind::Backend)));
}

fn abandon(id: u64) {
    let abandoned = JOBS.with_borrow_mut(|jobs| {
        #[cfg(target_os = "macos")]
        if jobs.get(&id).is_some_and(|job| job.printing.is_some()) {
            return None;
        }
        jobs.remove(&id)
    });
    #[cfg(target_os = "ios")]
    if let Some(job) = &abandoned {
        job.view.removeFromSuperview();
    }
    drop(abandoned);
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and Navigation does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = u64]
    struct Navigation;

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for Navigation {}

    impl Navigation {
        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, _view: &AnyObject, _navigation: Option<&AnyObject>) {
            let id = *self.ivars();
            later(move || loaded(id));
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn broke(&self, _view: &AnyObject, _navigation: Option<&AnyObject>, _error: &NSError) {
            let id = *self.ivars();
            later(move || failed(id));
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn refused(&self, _view: &AnyObject, _navigation: Option<&AnyObject>, _error: &NSError) {
            let id = *self.ivars();
            later(move || failed(id));
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn terminated(&self, _view: &AnyObject) {
            let id = *self.ivars();
            later(move || failed(id));
        }
    }
);

impl Navigation {
    fn new(mtm: MainThreadMarker, id: u64) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(id);
        // SAFETY: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }
}

#[cfg(target_os = "ios")]
mod ios {
    use objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{NSMutableData, NSObject, NSRange};
    use objc2_ui_kit::{
        UIGraphicsBeginPDFContextToData, UIGraphicsBeginPDFPage, UIGraphicsEndPDFContext,
        UIGraphicsGetPDFContextBounds, UIPrintPageRenderer, UIView,
    };

    use super::Answer;
    use crate::{
        error::{ErrorKind, PdfExportError},
        platform::html::{PAGE_HEIGHT_PT, PAGE_WIDTH_PT},
    };

    define_class!(
        // SAFETY: UIPrintPageRenderer is made to be subclassed and Renderer does not implement Drop.
        #[unsafe(super(UIPrintPageRenderer, NSObject))]
        #[ivars = (CGRect, CGRect)]
        struct Renderer;

        impl Renderer {
            #[unsafe(method(paperRect))]
            fn paper(&self) -> CGRect {
                self.ivars().0
            }

            #[unsafe(method(printableRect))]
            fn printable(&self) -> CGRect {
                self.ivars().1
            }
        }
    );

    impl Renderer {
        fn new(paper: CGRect, printable: CGRect) -> Retained<Self> {
            let this = Self::alloc().set_ivars((paper, printable));
            // SAFETY: UIPrintPageRenderer's init.
            unsafe { msg_send![super(this), init] }
        }
    }

    pub(super) fn render(view: &UIView, margin: f64) -> Answer {
        let paper = CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(PAGE_WIDTH_PT, PAGE_HEIGHT_PT),
        );
        let printable = CGRect::new(
            CGPoint::new(margin, margin),
            CGSize::new(PAGE_WIDTH_PT - 2.0 * margin, PAGE_HEIGHT_PT - 2.0 * margin),
        );
        let renderer = Renderer::new(paper, printable);
        let formatter = view.viewPrintFormatter();
        renderer.addPrintFormatter_startingAtPageAtIndex(&formatter, 0);
        let data = NSMutableData::new();
        // SAFETY: no document info dictionary is passed.
        unsafe { UIGraphicsBeginPDFContextToData(&data, paper, None) };
        let pages = renderer.numberOfPages().max(0);
        renderer.prepareForDrawingPages(NSRange::new(0, pages as usize));
        for page in 0..pages {
            UIGraphicsBeginPDFPage();
            renderer.drawPageAtIndex_inRect(page, UIGraphicsGetPDFContextBounds());
        }
        UIGraphicsEndPDFContext();
        if pages == 0 {
            return Err(PdfExportError::new(ErrorKind::Backend));
        }
        Ok(data.to_vec())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::{ffi::c_void, path::PathBuf};

    use objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
        runtime::ProtocolObject, sel,
    };
    use objc2_app_kit::{
        NSBackingStoreType, NSPrintInfo, NSPrintJobSavingURL, NSPrintOperation, NSPrintSaveJob,
        NSPrintingPaginationMode, NSView, NSWindow, NSWindowStyleMask,
    };
    use objc2_foundation::{NSObject, NSString, NSURL};

    use super::{JOBS, answer, failed, later};
    use crate::{
        error::{ErrorKind, PdfExportError},
        platform::html::{PAGE_HEIGHT_PT, PAGE_WIDTH_PT},
    };

    pub(super) struct Printing {
        _window: Retained<NSWindow>,
        _operation: Retained<NSPrintOperation>,
        _delegate: Retained<PrintDone>,
        file: PathBuf,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements and PrintDone does not implement Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = u64]
        struct PrintDone;

        impl PrintDone {
            #[unsafe(method(printOperationDidRun:success:contextInfo:))]
            fn ran(&self, _operation: &NSPrintOperation, success: bool, _context: *mut c_void) {
                let id = *self.ivars();
                later(move || finished(id, success));
            }
        }
    );

    impl PrintDone {
        fn new(mtm: MainThreadMarker, id: u64) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(id);
            // SAFETY: NSObject's init.
            unsafe { msg_send![super(this), init] }
        }
    }

    pub(super) fn print(id: u64, view: &NSView, margin: f64) {
        let Some(mtm) = MainThreadMarker::new() else {
            failed(id);
            return;
        };
        let file = std::env::temp_dir().join(format!(
            "nsh-pdf-export-html-{}-{id}.pdf",
            std::process::id()
        ));
        let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
        let info = NSPrintInfo::new();
        info.setPaperSize(objc2_core_foundation::CGSize::new(
            PAGE_WIDTH_PT,
            PAGE_HEIGHT_PT,
        ));
        info.setTopMargin(margin);
        info.setBottomMargin(margin);
        info.setLeftMargin(margin);
        info.setRightMargin(margin);
        info.setHorizontallyCentered(false);
        info.setVerticallyCentered(false);
        info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
        info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
        // SAFETY: AppKit's constant strings, and the value the saving URL key takes is an NSURL.
        unsafe {
            info.setJobDisposition(NSPrintSaveJob);
            info.dictionary()
                .setObject_forKey(&url, ProtocolObject::from_ref(NSPrintJobSavingURL));
        }
        let frame = view.bounds();
        // SAFETY: the window is never shown and is not released by closing it.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setContentView(Some(view));
        // SAFETY: the view is a WKWebView and the print info is complete.
        let operation: Retained<NSPrintOperation> =
            unsafe { msg_send![view, printOperationWithPrintInfo: &*info] };
        operation.setShowsPrintPanel(false);
        operation.setShowsProgressPanel(false);
        if let Some(printed) = operation.view() {
            printed.setFrame(view.bounds());
        }
        let delegate = PrintDone::new(mtm, id);
        let kept = JOBS.with_borrow_mut(|jobs| {
            jobs.get_mut(&id).map(|job| {
                job.printing = Some(Printing {
                    _window: window.clone(),
                    _operation: operation.clone(),
                    _delegate: delegate.clone(),
                    file,
                });
            })
        });
        if kept.is_none() {
            return;
        }
        // SAFETY: the selector is PrintDone's, and the delegate lives in the job until it runs.
        unsafe {
            operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                &window,
                Some(&delegate),
                Some(sel!(printOperationDidRun:success:contextInfo:)),
                std::ptr::null_mut(),
            );
        }
    }

    fn finished(id: u64, success: bool) {
        let file = JOBS.with_borrow(|jobs| {
            jobs.get(&id)
                .and_then(|job| job.printing.as_ref())
                .map(|printing| printing.file.clone())
        });
        let Some(file) = file else {
            return;
        };
        let bytes = std::fs::read(&file).ok().filter(|bytes| !bytes.is_empty());
        let _ = std::fs::remove_file(&file);
        match bytes {
            Some(bytes) if success => answer(id, Ok(bytes)),
            _ => answer(id, Err(PdfExportError::new(ErrorKind::Backend))),
        }
    }
}
