use std::{
    cell::RefCell,
    ptr::NonNull,
    rc::Rc,
    sync::atomic::{AtomicI64, Ordering},
};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    MainThreadMarker,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSData, NSError, NSString};
use objc2_ui_kit::{UIDevice, UIPrintInfo, UIPrintInteractionController, UIUserInterfaceIdiom};
use tokio::sync::oneshot;

use crate::{
    backend::PrintJob,
    error::{ErrorKind, PdfExportError},
    export::DIALOG_BOUND,
    task,
};

static JOB_IDS: AtomicI64 = AtomicI64::new(0);

type Answer = Result<PrintJob, PdfExportError>;

struct Dismiss(bool);

impl Drop for Dismiss {
    fn drop(&mut self) {
        if self.0 {
            dismiss();
        }
    }
}

pub(super) fn dismiss() {
    DispatchQueue::main().exec_async(|| {
        if let Some(mtm) = MainThreadMarker::new() {
            UIPrintInteractionController::sharedPrintController(mtm).dismissAnimated(false);
        }
    });
}

pub(super) async fn print(pdf: Vec<u8>, job_name: Option<String>, copies: u32) -> Answer {
    if pdf.is_empty() {
        return Err(PdfExportError::new(ErrorKind::InvalidArgument));
    }
    let (sender, receiver) = oneshot::channel();
    let mut unanswered = Dismiss(true);
    DispatchQueue::main().exec_async(move || present(&pdf, job_name.as_deref(), copies, sender));
    let answer = task::bounded(DIALOG_BOUND, receiver).await?;
    unanswered.0 = false;
    answer.unwrap_or_else(|_| Err(PdfExportError::new(ErrorKind::Backend)))
}

fn present(pdf: &[u8], job_name: Option<&str>, copies: u32, sender: oneshot::Sender<Answer>) {
    let Some(mtm) = MainThreadMarker::new() else {
        let _ = sender.send(Err(PdfExportError::new(ErrorKind::Backend)));
        return;
    };
    if !UIPrintInteractionController::isPrintingAvailable(mtm) {
        let _ = sender.send(Err(PdfExportError::new(ErrorKind::NoPrinter)));
        return;
    }
    let sheet = UIPrintInteractionController::sharedPrintController(mtm);
    let info = UIPrintInfo::printInfo(mtm);
    if let Some(name) = job_name {
        info.setJobName(&NSString::from_str(name));
    }
    sheet.setPrintInfo(Some(&info));
    let item: Retained<AnyObject> =
        Retained::into_super(Retained::into_super(NSData::with_bytes(pdf)));
    let items = NSArray::from_retained_slice(&vec![item; copies as usize]);
    // SAFETY: a plain NSData is one of printingItems' documented kinds.
    unsafe { sheet.setPrintingItems(Some(&items)) };

    let sender = Rc::new(RefCell::new(Some(sender)));
    let answered = sender.clone();
    let completion: RcBlock<dyn Fn(NonNull<UIPrintInteractionController>, Bool, *mut NSError)> =
        RcBlock::new(
            move |_sheet: NonNull<UIPrintInteractionController>,
                  printed: Bool,
                  error: *mut NSError| {
                let answer = if !error.is_null() {
                    Err(PdfExportError::new(ErrorKind::PrintFailed))
                } else if printed.as_bool() {
                    Ok(PrintJob {
                        id: JOB_IDS.fetch_add(1, Ordering::Relaxed) + 1,
                    })
                } else {
                    Err(PdfExportError::new(ErrorKind::Cancelled))
                };
                if let Some(sender) = answered.borrow_mut().take() {
                    let _ = sender.send(answer);
                }
            },
        );
    let pad = UIDevice::currentDevice(mtm).userInterfaceIdiom() == UIUserInterfaceIdiom::Pad;
    let shown = if pad {
        nsh_platform_ios::presenting_controller(mtm)
            .and_then(|controller| controller.view())
            .is_some_and(|view| {
                let size = view.bounds().size;
                let anchor = CGRect::new(
                    CGPoint::new(size.width / 2.0, size.height / 2.0),
                    CGSize::new(1.0, 1.0),
                );
                // SAFETY: UIKit copies the block and the view is on screen.
                unsafe {
                    sheet.presentFromRect_inView_animated_completionHandler(
                        anchor,
                        &view,
                        true,
                        RcBlock::as_ptr(&completion),
                    )
                }
            })
    } else {
        // SAFETY: UIKit copies the block at present time.
        unsafe { sheet.presentAnimated_completionHandler(true, RcBlock::as_ptr(&completion)) }
    };
    if !shown && let Some(sender) = sender.borrow_mut().take() {
        let _ = sender.send(Err(PdfExportError::new(ErrorKind::InProgress)));
    }
}
