use std::{
    panic::AssertUnwindSafe,
    path::PathBuf,
    pin::Pin,
    sync::atomic::{AtomicI64, Ordering},
    time::Duration,
};

use nsh::jni::{
    JNIEnv,
    objects::{JClass, JObject, JString, JValue},
    sys::jobject,
};
use nsh_core::prelude::run_on_main_thread;

use crate::{
    backend::PrintJob,
    error::{ErrorKind, PdfExportError},
    export::DIALOG_BOUND,
    platform::html::Page,
    task,
};

const BRIDGE: &str = "dev.supernsh.nsh.pdf.PdfBridge";
const HTML: &str = "android.print.NshPdfHtml";
const DEFAULT_JOB_NAME: &str = "PDF document";
const CALL_BOUND: Duration = Duration::from_secs(60);

const OK: i32 = 0;
const CANCELLED: i32 = 1;
const NO_SERVICE: i32 = 3;
const NO_ACTIVITY: i32 = 4;
const TIMEOUT: i32 = 5;

static NEXT: AtomicI64 = AtomicI64::new(1);
static CANCELS: AtomicI64 = AtomicI64::new(0);

struct Remove(PathBuf);

impl Drop for Remove {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn status(code: i32) -> Result<(), PdfExportError> {
    let kind = match code {
        OK => return Ok(()),
        CANCELLED => ErrorKind::Cancelled,
        NO_SERVICE | NO_ACTIVITY => ErrorKind::NotAvailable,
        TIMEOUT => ErrorKind::Timeout,
        _ => ErrorKind::PrintFailed,
    };
    Err(PdfExportError::new(kind))
}

fn millis(bound: Duration) -> i64 {
    i64::try_from(bound.as_millis()).unwrap_or(i64::MAX)
}

fn call<R>(
    work: impl FnOnce(&mut JNIEnv<'_>) -> nsh::jni::errors::Result<R>,
) -> Result<R, PdfExportError> {
    nsh::with_env(work).map_err(|_| PdfExportError::new(ErrorKind::Backend))
}

fn application<'local>() -> JObject<'local> {
    // SAFETY: NSH stores the application context, a global reference that lives with the process.
    unsafe { JObject::from_raw(ndk_context::android_context().context() as jobject) }
}

fn class<'local>(env: &mut JNIEnv<'local>, name: &str) -> nsh::jni::errors::Result<JClass<'local>> {
    let loader = env
        .call_method(
            application(),
            "getClassLoader",
            "()Ljava/lang/ClassLoader;",
            &[],
        )?
        .l()?;
    let name = env.new_string(name)?;
    let class = env
        .call_method(
            loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&name)],
        )?
        .l()?;
    Ok(JClass::from(class))
}

fn text(env: &mut JNIEnv<'_>, object: JObject<'_>) -> nsh::jni::errors::Result<String> {
    let object = JString::from(object);
    Ok(env.get_string(&object)?.into())
}

fn cache_file(name: &str) -> Result<PathBuf, PdfExportError> {
    let folder = call(|env| {
        let folder = env
            .call_method(application(), "getCacheDir", "()Ljava/io/File;", &[])?
            .l()?;
        let path = env
            .call_method(folder, "getAbsolutePath", "()Ljava/lang/String;", &[])?
            .l()?;
        text(env, path)
    })?;
    Ok(PathBuf::from(folder).join(name))
}

pub(super) async fn print(
    pdf: Vec<u8>,
    job_name: Option<String>,
) -> Result<PrintJob, PdfExportError> {
    let key = NEXT.fetch_add(1, Ordering::Relaxed);
    let file = cache_file(&format!("nsh-pdf-print-{}-{key}.pdf", std::process::id()))?;
    let _remove = Remove(file.clone());
    let written = file.clone();
    task::blocking(move || std::fs::write(written, pdf))
        .await?
        .map_err(|_| PdfExportError::new(ErrorKind::PrintFailed))?;
    let path = file.to_string_lossy().into_owned();
    let name = job_name.unwrap_or_else(|| DEFAULT_JOB_NAME.to_owned());
    let show = move || {
        call(|env| {
            let Some(activity) = nsh::presenting_activity(env)? else {
                return Ok(NO_ACTIVITY);
            };
            let bridge = class(env, BRIDGE)?;
            let path = env.new_string(path)?;
            let name = env.new_string(name)?;
            env.call_static_method(
                &bridge,
                "print",
                "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;J)I",
                &[
                    JValue::Object(activity.as_obj()),
                    JValue::Object(&path),
                    JValue::Object(&name),
                    JValue::Long(key),
                ],
            )?
            .i()
        })
    };
    // why: NSH panics when its main thread is asked for from outside its engine thread.
    let started = std::panic::catch_unwind(AssertUnwindSafe(|| run_on_main_thread(show)))
        .map_err(|_| PdfExportError::new(ErrorKind::NotAvailable))?;
    let started = task::bounded(CALL_BOUND, started)
        .await?
        .map_err(|_| PdfExportError::new(ErrorKind::Backend))??;
    status(started)?;
    let waited = task::blocking(move || {
        call(|env| {
            let bridge = class(env, BRIDGE)?;
            env.call_static_method(
                &bridge,
                "await",
                "(JJ)I",
                &[JValue::Long(key), JValue::Long(millis(DIALOG_BOUND))],
            )?
            .i()
        })
    });
    status(task::bounded(DIALOG_BOUND, waited).await???)?;
    Ok(PrintJob { id: key })
}

pub(super) fn cancel() -> Result<(), PdfExportError> {
    CANCELS.fetch_add(1, Ordering::SeqCst);
    call(|env| {
        let bridge = class(env, BRIDGE)?;
        env.call_static_method(&bridge, "cancelAll", "()V", &[])?
            .v()
    })
}

pub(super) async fn save_dialog(
    bytes: Vec<u8>,
    suggested_name: &str,
) -> Result<PathBuf, PdfExportError> {
    let cancels = CANCELS.load(Ordering::SeqCst);
    let started = call(|env| {
        let action = env.new_string("android.intent.action.CREATE_DOCUMENT")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )?;
        let category = env.new_string("android.intent.category.OPENABLE")?;
        env.call_method(
            &intent,
            "addCategory",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&category)],
        )?;
        let kind = env.new_string("application/pdf")?;
        env.call_method(
            &intent,
            "setType",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&kind)],
        )?;
        let key = env.new_string("android.intent.extra.TITLE")?;
        let title = env.new_string(suggested_name)?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&key), JValue::Object(&title)],
        )?;
        let answer: Pin<Box<dyn Future<Output = _> + Send>> =
            Box::pin(nsh::activity::start_for_result(env, &intent));
        Ok(answer)
    })?;
    let answer = task::bounded(DIALOG_BOUND, started)
        .await?
        .map_err(|error| {
            use nsh::activity::ActivityError;
            PdfExportError::new(match error {
                ActivityError::NotStarted
                | ActivityError::NoActivity(_)
                | ActivityError::NotFound => ErrorKind::NotAvailable,
                _ => ErrorKind::Backend,
            })
        })?;
    if answer.code != nsh::activity::RESULT_OK {
        return Err(PdfExportError::new(ErrorKind::Cancelled));
    }
    let data = answer
        .data
        .ok_or_else(|| PdfExportError::new(ErrorKind::Backend))?;
    let target = call(|env| {
        let uri = env
            .call_method(data.as_obj(), "getData", "()Landroid/net/Uri;", &[])?
            .l()?;
        let uri = env
            .call_method(uri, "toString", "()Ljava/lang/String;", &[])?
            .l()?;
        text(env, uri)
    })?;
    if CANCELS.load(Ordering::SeqCst) != cancels {
        discard(&target)?;
        return Err(PdfExportError::new(ErrorKind::Cancelled));
    }
    let written = target.clone();
    let saved = task::blocking(move || {
        call(|env| {
            let bridge = class(env, BRIDGE)?;
            let target = env.new_string(written)?;
            let bytes = env.byte_array_from_slice(&bytes)?;
            env.call_static_method(
                &bridge,
                "save",
                "(Landroid/content/Context;Ljava/lang/String;[B)Z",
                &[
                    JValue::Object(&application()),
                    JValue::Object(&target),
                    JValue::Object(&bytes),
                ],
            )?
            .z()
        })
    });
    if !task::bounded(CALL_BOUND, saved).await??? {
        return Err(PdfExportError::new(ErrorKind::WriteFailed));
    }
    Ok(PathBuf::from(target))
}

fn discard(target: &str) -> Result<(), PdfExportError> {
    call(|env| {
        let bridge = class(env, BRIDGE)?;
        let target = env.new_string(target)?;
        env.call_static_method(
            &bridge,
            "discard",
            "(Landroid/content/Context;Ljava/lang/String;)V",
            &[JValue::Object(&application()), JValue::Object(&target)],
        )?
        .v()
    })
}

pub(super) async fn convert(page: Page) -> Result<Vec<u8>, PdfExportError> {
    let key = NEXT.fetch_add(1, Ordering::Relaxed);
    let file = cache_file(&format!("nsh-pdf-html-{}-{key}.pdf", std::process::id()))?;
    let _remove = Remove(file.clone());
    let path = file.to_string_lossy().into_owned();
    let margin = (page.margin_pt / 72.0 * 1000.0).round() as i32;
    let converted = task::blocking(move || {
        call(|env| {
            let converter = class(env, HTML)?;
            let html = env.new_string(page.html)?;
            let base = match page.base_url {
                Some(url) => JObject::from(env.new_string(url)?),
                None => JObject::null(),
            };
            let path = env.new_string(path)?;
            env.call_static_method(
                &converter,
                "convert",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;ILjava/lang/String;J)I",
                &[
                    JValue::Object(&application()),
                    JValue::Object(&html),
                    JValue::Object(&base),
                    JValue::Int(margin),
                    JValue::Object(&path),
                    JValue::Long(millis(CALL_BOUND)),
                ],
            )?
            .i()
        })
    });
    let code = task::bounded(CALL_BOUND + Duration::from_secs(5), converted).await???;
    match code {
        OK => {}
        TIMEOUT => return Err(PdfExportError::new(ErrorKind::Timeout)),
        _ => return Err(PdfExportError::new(ErrorKind::Backend)),
    }
    let bytes = std::fs::read(&file).map_err(|_| PdfExportError::new(ErrorKind::Backend))?;
    if bytes.is_empty() {
        return Err(PdfExportError::new(ErrorKind::Backend));
    }
    Ok(bytes)
}
