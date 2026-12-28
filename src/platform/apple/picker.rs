use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use dispatch2::DispatchQueue;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::ProtocolObject,
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{UIDocumentPickerDelegate, UIDocumentPickerViewController};
use tokio::sync::oneshot;

use crate::{
    error::{ErrorKind, PdfExportError},
    export::DIALOG_BOUND,
    platform::write_atomically,
    task,
};

type Answer = Result<PathBuf, PdfExportError>;

struct Open {
    picker: Retained<UIDocumentPickerViewController>,
    _delegate: Retained<Delegate>,
    sender: oneshot::Sender<Answer>,
}

thread_local! {
    static OPEN: RefCell<HashMap<u64, Open>> = RefCell::new(HashMap::new());
}

static NEXT: AtomicU64 = AtomicU64::new(1);

struct Cleanup {
    id: u64,
    folder: PathBuf,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let id = self.id;
        let folder = std::mem::take(&mut self.folder);
        DispatchQueue::main().exec_async(move || {
            if let Some(open) = OPEN.with_borrow_mut(|open| open.remove(&id)) {
                open.picker
                    .dismissViewControllerAnimated_completion(false, None);
            }
            let _ = std::fs::remove_dir_all(folder);
        });
    }
}

fn file_name(suggested: &str) -> &str {
    Path::new(suggested)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("document.pdf")
}

pub(super) fn cancel() {
    DispatchQueue::main().exec_async(|| {
        for (_, open) in OPEN.with_borrow_mut(std::mem::take) {
            open.picker
                .dismissViewControllerAnimated_completion(true, None);
            let _ = open
                .sender
                .send(Err(PdfExportError::new(ErrorKind::Cancelled)));
        }
    });
}

pub(super) async fn export(bytes: Vec<u8>, suggested_name: &str) -> Answer {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("nsh-pdf-export-{}-{id}", std::process::id()));
    let file = folder.join(file_name(suggested_name));
    let cleanup = Cleanup { id, folder };
    let staged = file.clone();
    task::blocking(move || write_atomically(&staged, &bytes)).await??;
    let (sender, receiver) = oneshot::channel();
    DispatchQueue::main().exec_async(move || present(id, &file, sender));
    let answer = task::bounded(DIALOG_BOUND, receiver).await?;
    drop(cleanup);
    answer.unwrap_or_else(|_| Err(PdfExportError::new(ErrorKind::Backend)))
}

fn present(id: u64, file: &Path, sender: oneshot::Sender<Answer>) {
    let Some(mtm) = MainThreadMarker::new() else {
        let _ = sender.send(Err(PdfExportError::new(ErrorKind::Backend)));
        return;
    };
    let Some(presenter) = nsh_platform_ios::presenting_controller(mtm) else {
        let _ = sender.send(Err(PdfExportError::new(ErrorKind::NotAvailable)));
        return;
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
    let urls = NSArray::from_retained_slice(&[url]);
    let picker = UIDocumentPickerViewController::initForExportingURLs_asCopy(
        UIDocumentPickerViewController::alloc(mtm),
        &urls,
        true,
    );
    let delegate = Delegate::new(mtm, id);
    picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    OPEN.with_borrow_mut(|open| {
        open.insert(
            id,
            Open {
                picker: picker.clone(),
                _delegate: delegate,
                sender,
            },
        );
    });
    presenter.presentViewController_animated_completion(&picker, true, None);
}

fn finish(id: u64, answer: Answer) {
    DispatchQueue::main().exec_async(move || {
        if let Some(open) = OPEN.with_borrow_mut(|open| open.remove(&id)) {
            let _ = open.sender.send(answer);
        }
    });
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and Delegate does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = u64]
    struct Delegate;

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the signatures match UIDocumentPickerDelegate's.
    unsafe impl UIDocumentPickerDelegate for Delegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn picked(&self, _controller: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            let path = urls
                .firstObject()
                .and_then(|url| url.path())
                .map(|path| PathBuf::from(path.to_string()));
            finish(
                *self.ivars(),
                path.ok_or_else(|| PdfExportError::new(ErrorKind::Backend)),
            );
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self, _controller: &UIDocumentPickerViewController) {
            finish(
                *self.ivars(),
                Err(PdfExportError::new(ErrorKind::Cancelled)),
            );
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker, id: u64) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(id);
        // SAFETY: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }
}
