use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CString, c_char, c_void},
    panic::{self, AssertUnwindSafe},
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

use gtk::{
    glib::{
        self,
        translate::{from_glib, from_glib_full},
    },
    prelude::*,
};
use tokio::sync::oneshot;

use crate::{
    error::{ErrorKind, PdfExportError},
    platform::html::Page,
    task,
};

const WEBKIT: &str = "libwebkitgtk-6.0.so.4";
const CALL_BOUND: Duration = Duration::from_secs(60);
const START_BOUND: Duration = Duration::from_secs(10);
const LOAD_FINISHED: i32 = 3;

type Answer = Result<(), PdfExportError>;

struct Api {
    view_type: unsafe extern "C" fn() -> glib::ffi::GType,
    settings_type: unsafe extern "C" fn() -> glib::ffi::GType,
    load_html: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char),
    print_new: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    print: unsafe extern "C" fn(*mut c_void),
    _library: libloading::Library,
}

impl Api {
    fn load() -> Option<Self> {
        // SAFETY: WebKitGTK's initializers need nothing from this process.
        let library = unsafe { libloading::Library::new(WEBKIT) }.ok()?;
        // SAFETY: each signature is the one WebKitGTK 6.0's headers declare.
        unsafe {
            let view_type = *library.get(b"webkit_web_view_get_type\0").ok()?;
            let settings_type = *library.get(b"webkit_settings_get_type\0").ok()?;
            let load_html = *library.get(b"webkit_web_view_load_html\0").ok()?;
            let print_new = *library.get(b"webkit_print_operation_new\0").ok()?;
            let print = *library.get(b"webkit_print_operation_print\0").ok()?;
            Some(Self {
                view_type,
                settings_type,
                load_html,
                print_new,
                print,
                _library: library,
            })
        }
    }
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(Api::load).as_ref()
}

pub(super) fn available() -> bool {
    api().is_some()
}

struct Job {
    view: glib::Object,
    operation: Option<glib::Object>,
    failed: bool,
    margin: f64,
    target: glib::GString,
    sender: oneshot::Sender<Answer>,
}

thread_local! {
    static JOBS: RefCell<HashMap<u64, Job>> = RefCell::new(HashMap::new());
}

struct Cleanup {
    id: u64,
    output: PathBuf,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let id = self.id;
        glib::idle_add_once(move || {
            let job = JOBS.with_borrow_mut(|jobs| jobs.remove(&id));
            drop(job);
        });
        let _ = std::fs::remove_file(&self.output);
    }
}

fn ensure_loop() -> Result<(), PdfExportError> {
    if glib::MainContext::default().acquire().is_err() {
        return Ok(());
    }
    static STARTED: OnceLock<bool> = OnceLock::new();
    let started = *STARTED.get_or_init(|| {
        let (ready, started) = mpsc::channel();
        std::thread::spawn(move || {
            let context = glib::MainContext::default();
            let Ok(_owned) = context.acquire() else {
                let _ = ready.send(false);
                return;
            };
            if gtk::init().is_err() {
                let _ = ready.send(false);
                return;
            }
            let main_loop = glib::MainLoop::new(Some(&context), false);
            let _ = ready.send(true);
            main_loop.run();
        });
        started.recv_timeout(START_BOUND).unwrap_or(false)
    });
    if started {
        Ok(())
    } else {
        Err(PdfExportError::new(ErrorKind::NotAvailable))
    }
}

pub(super) async fn convert(page: Page) -> Result<Vec<u8>, PdfExportError> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let invalid = |_| PdfExportError::new(ErrorKind::InvalidArgument);
    let html = CString::new(page.html).map_err(invalid)?;
    let base = page
        .base_url
        .map(CString::new)
        .transpose()
        .map_err(invalid)?;
    if !task::blocking(available).await? {
        return Err(PdfExportError::new(ErrorKind::NotAvailable));
    }
    task::blocking(ensure_loop).await??;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let output = std::env::temp_dir().join(format!(
        "nsh-pdf-export-html-{}-{id}.pdf",
        std::process::id()
    ));
    let target = glib::filename_to_uri(&output, None)
        .map_err(|_| PdfExportError::new(ErrorKind::Backend))?;
    let _cleanup = Cleanup {
        id,
        output: output.clone(),
    };
    let (sender, receiver) = oneshot::channel();
    let margin = page.margin_pt;
    glib::idle_add_once(move || {
        guarded(id, move || {
            start(id, &html, base.as_ref(), margin, target, sender);
        });
    });
    task::bounded(CALL_BOUND, receiver)
        .await?
        .unwrap_or_else(|_| Err(PdfExportError::new(ErrorKind::Backend)))?;
    std::fs::read(&output)
        .ok()
        .filter(|bytes| !bytes.is_empty())
        .ok_or_else(|| PdfExportError::new(ErrorKind::Backend))
}

fn start(
    id: u64,
    html: &CString,
    base: Option<&CString>,
    margin: f64,
    target: glib::GString,
    sender: oneshot::Sender<Answer>,
) {
    let Some(api) = api().filter(|_| gtk::init().is_ok()) else {
        let _ = sender.send(Err(PdfExportError::new(ErrorKind::NotAvailable)));
        return;
    };
    // SAFETY: the getters take nothing and return WebKitSettings' and WebKitWebView's types.
    let (settings_kind, view_kind): (glib::Type, glib::Type) = unsafe {
        (
            from_glib((api.settings_type)()),
            from_glib((api.view_type)()),
        )
    };
    let settings = glib::Object::with_type(settings_kind);
    settings.set_property("enable-javascript", false);
    let view = glib::Object::builder_with_type(view_kind)
        .property("settings", &settings)
        .build();
    view.connect_local("load-changed", false, move |values| {
        guarded(id, || {
            let finished = values
                .get(1)
                .and_then(glib::EnumValue::from_value)
                .is_some_and(|(_, event)| event.value() == LOAD_FINISHED);
            if finished {
                glib::idle_add_local_once(move || guarded(id, || print(id)));
            }
        });
        None
    });
    view.connect_local("load-failed", false, move |_| {
        guarded(id, || finish(id, true));
        Some(true.to_value())
    });
    view.connect_local("web-process-terminated", false, move |_| {
        guarded(id, || finish(id, true));
        None
    });
    let object = view.clone();
    JOBS.with_borrow_mut(|jobs| {
        jobs.insert(
            id,
            Job {
                view,
                operation: None,
                failed: false,
                margin,
                target,
                sender,
            },
        );
    });
    // SAFETY: a live WebKitWebView and NUL-terminated strings that outlive the call.
    unsafe {
        (api.load_html)(
            object.as_ptr().cast(),
            html.as_ptr(),
            base.map_or(std::ptr::null(), |base| base.as_ptr()),
        );
    }
}

fn print(id: u64) {
    let Some(api) = api() else {
        return;
    };
    let Some((view, margin, target)) = JOBS.with_borrow(|jobs| {
        jobs.get(&id)
            .filter(|job| job.operation.is_none() && !job.failed)
            .map(|job| (job.view.clone(), job.margin, job.target.clone()))
    }) else {
        return;
    };
    // SAFETY: a live WebKitWebView; the new operation is returned with one reference.
    let operation: glib::Object = unsafe {
        from_glib_full((api.print_new)(view.as_ptr().cast()).cast::<glib::gobject_ffi::GObject>())
    };
    let settings = gtk::PrintSettings::new();
    settings.set_printer(&glib::dgettext(Some("gtk40"), "Print to File"));
    settings.set("output-file-format", Some("pdf"));
    settings.set("output-uri", Some(&target));
    let setup = gtk::PageSetup::new();
    setup.set_paper_size(&gtk::PaperSize::new(Some("iso_a4")));
    setup.set_top_margin(margin, gtk::Unit::Points);
    setup.set_bottom_margin(margin, gtk::Unit::Points);
    setup.set_left_margin(margin, gtk::Unit::Points);
    setup.set_right_margin(margin, gtk::Unit::Points);
    operation.set_property("print-settings", &settings);
    operation.set_property("page-setup", &setup);
    operation.connect_local("failed", false, move |_| {
        guarded(id, || {
            JOBS.with_borrow_mut(|jobs| {
                if let Some(job) = jobs.get_mut(&id) {
                    job.failed = true;
                }
            });
        });
        None
    });
    operation.connect_local("finished", false, move |_| {
        guarded(id, || {
            glib::idle_add_local_once(move || guarded(id, || finish(id, false)));
        });
        None
    });
    let object = operation.clone();
    JOBS.with_borrow_mut(|jobs| {
        if let Some(job) = jobs.get_mut(&id) {
            job.operation = Some(operation);
        }
    });
    // SAFETY: a live WebKitPrintOperation.
    unsafe { (api.print)(object.as_ptr().cast()) };
}

fn guarded(id: u64, work: impl FnOnce()) {
    if panic::catch_unwind(AssertUnwindSafe(work)).is_err() {
        finish(id, true);
    }
}

fn finish(id: u64, failed: bool) {
    if let Some(job) = JOBS.with_borrow_mut(|jobs| jobs.remove(&id)) {
        let answer = if failed || job.failed {
            Err(PdfExportError::new(ErrorKind::Backend))
        } else {
            Ok(())
        };
        let _ = job.sender.send(answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_in_a_callback_answers_the_job_with_a_backend_error() {
        let (sender, mut receiver) = oneshot::channel();
        JOBS.with_borrow_mut(|jobs| {
            jobs.insert(
                0,
                Job {
                    view: glib::Object::new::<glib::Object>(),
                    operation: None,
                    failed: false,
                    margin: 0.0,
                    target: glib::GString::from("file:///unused"),
                    sender,
                },
            );
        });
        guarded(0, || panic!("a callback failed"));
        let answer = receiver.try_recv().expect("the job was answered");
        assert_eq!(answer.unwrap_err().kind(), ErrorKind::Backend);
    }
}
