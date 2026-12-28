use std::ffi::{CStr, CString, c_char, c_int};
use std::ptr::{null, null_mut};
use std::time::Duration;

use crate::backend::{PrintJob, Printer};
use crate::error::{ErrorKind, PdfExportError};
use crate::task;

const CALL_BOUND: Duration = Duration::from_secs(30);

pub(super) async fn print_pdf(
    pdf: Vec<u8>,
    printer: Option<String>,
    job_name: Option<String>,
    copies: u32,
) -> Result<PrintJob, PdfExportError> {
    let job = task::blocking(move || print(&pdf, printer.as_deref(), job_name.as_deref(), copies));
    let id = task::bounded(CALL_BOUND, job).await???;
    Ok(PrintJob { id: i64::from(id) })
}

pub(super) async fn list_printers() -> Result<Vec<Printer>, PdfExportError> {
    task::bounded(CALL_BOUND, task::blocking(list)).await??
}

#[repr(C)]
struct CupsOption {
    name: *mut c_char,
    value: *mut c_char,
}

#[repr(C)]
struct CupsDest {
    name: *mut c_char,
    instance: *mut c_char,
    is_default: c_int,
    num_options: c_int,
    options: *mut CupsOption,
}

#[repr(C)]
struct Http {
    _private: [u8; 0],
}

const HTTP_STATUS_CONTINUE: c_int = 100;
const LAST_SUCCESS_STATUS: c_int = 0x00ff;
const FIRST_ERROR_STATUS: c_int = 0x0400;
const IPP_STATUS_ERROR_NOT_FOUND: c_int = 0x0406;
const FORMAT_PDF: &CStr = c"application/pdf";
const DEFAULT_JOB_NAME: &str = "PDF document";
const WRITE_CHUNK: usize = 64 * 1024;

#[link(name = "cups")]
unsafe extern "C" {
    fn cupsGetDests(dests: *mut *mut CupsDest) -> c_int;
    fn cupsGetDest(
        name: *const c_char,
        instance: *const c_char,
        num_dests: c_int,
        dests: *mut CupsDest,
    ) -> *mut CupsDest;
    fn cupsCreateJob(
        http: *mut Http,
        name: *const c_char,
        title: *const c_char,
        num_options: c_int,
        options: *mut CupsOption,
    ) -> c_int;
    fn cupsStartDocument(
        http: *mut Http,
        name: *const c_char,
        job_id: c_int,
        docname: *const c_char,
        format: *const c_char,
        last_document: c_int,
    ) -> c_int;
    fn cupsWriteRequestData(http: *mut Http, buffer: *const c_char, length: usize) -> c_int;
    fn cupsFinishDocument(http: *mut Http, name: *const c_char) -> c_int;
    fn cupsAddOption(
        name: *const c_char,
        value: *const c_char,
        num_options: c_int,
        options: *mut *mut CupsOption,
    ) -> c_int;
    fn cupsFreeOptions(num_options: c_int, options: *mut CupsOption);
    fn cupsFreeDests(num_dests: c_int, dests: *mut CupsDest);
    fn cupsCancelJob(name: *const c_char, job_id: c_int) -> c_int;
    fn cupsLastError() -> c_int;
}

fn accepted(status: c_int) -> bool {
    (0..=LAST_SUCCESS_STATUS).contains(&status)
}

fn server_failed(status: c_int) -> bool {
    status >= FIRST_ERROR_STATUS && status != IPP_STATUS_ERROR_NOT_FOUND
}

fn server_check() -> Result<(), PdfExportError> {
    // SAFETY: reads CUPS' thread-local last error; no preconditions.
    let status = unsafe { cupsLastError() };
    if server_failed(status) {
        return Err(PdfExportError::with_status(
            ErrorKind::Backend,
            i64::from(status),
        ));
    }
    Ok(())
}

fn list() -> Result<Vec<Printer>, PdfExportError> {
    let mut dests: *mut CupsDest = null_mut();
    // SAFETY: writes only through the out-pointer we own.
    let count = unsafe { cupsGetDests(&mut dests) };
    let mut printers = Vec::new();
    if !dests.is_null() {
        for index in 0..count {
            // SAFETY: index stays below count, so it addresses CUPS' array.
            let dest = unsafe { &*dests.add(index as usize) };
            if !dest.name.is_null() {
                // SAFETY: CUPS owns the string and NUL-terminates it.
                let name = unsafe { CStr::from_ptr(dest.name) };
                printers.push(Printer {
                    name: name.to_string_lossy().into_owned(),
                    is_default: dest.is_default != 0,
                });
            }
        }
        // SAFETY: dests is CUPS' array holding exactly count entries.
        unsafe { cupsFreeDests(count, dests) };
    }
    if printers.is_empty() {
        server_check()?;
    }
    Ok(printers)
}

fn print(
    pdf: &[u8],
    printer: Option<&str>,
    job_name: Option<&str>,
    copies: u32,
) -> Result<i32, PdfExportError> {
    if pdf.is_empty() {
        return Err(PdfExportError::new(ErrorKind::InvalidArgument));
    }
    let printer = printer
        .map(CString::new)
        .transpose()
        .map_err(|_| PdfExportError::new(ErrorKind::InvalidArgument))?;
    let title = CString::new(job_name.unwrap_or(DEFAULT_JOB_NAME))
        .map_err(|_| PdfExportError::new(ErrorKind::InvalidArgument))?;
    let Some(name) = destination(printer.as_deref())? else {
        return Err(PdfExportError::new(ErrorKind::NoPrinter));
    };

    let mut options: *mut CupsOption = null_mut();
    let num_options = if copies == 1 {
        0
    } else {
        let value = CString::new(copies.to_string()).expect("no NUL in a formatted u32");
        // SAFETY: options starts as CUPS' empty list (null) per contract.
        unsafe { cupsAddOption(c"copies".as_ptr(), value.as_ptr(), 0, &mut options) }
    };

    // SAFETY: null http is CUPS_HTTP_DEFAULT; the strings outlive the call.
    let job_id = unsafe {
        cupsCreateJob(
            null_mut(),
            name.as_ptr(),
            title.as_ptr(),
            num_options,
            options,
        )
    };
    // SAFETY: options holds exactly the num_options entries added above.
    unsafe { cupsFreeOptions(num_options, options) };
    if job_id <= 0 {
        // SAFETY: reads CUPS' thread-local last error; no preconditions.
        return Err(failed(unsafe { cupsLastError() }));
    }

    // SAFETY: null http is CUPS_HTTP_DEFAULT; one document, so last = 1.
    let status = unsafe {
        cupsStartDocument(
            null_mut(),
            name.as_ptr(),
            job_id,
            title.as_ptr(),
            FORMAT_PDF.as_ptr(),
            1,
        )
    };
    if status != HTTP_STATUS_CONTINUE {
        return Err(cancelled(name.as_ptr(), job_id, status));
    }
    for chunk in pdf.chunks(WRITE_CHUNK) {
        // SAFETY: the pointer and length describe this borrowed chunk.
        let status =
            unsafe { cupsWriteRequestData(null_mut(), chunk.as_ptr().cast(), chunk.len()) };
        if status != HTTP_STATUS_CONTINUE {
            return Err(cancelled(name.as_ptr(), job_id, status));
        }
    }
    // SAFETY: null http is CUPS_HTTP_DEFAULT.
    let status = unsafe { cupsFinishDocument(null_mut(), name.as_ptr()) };
    if !accepted(status) {
        return Err(cancelled(name.as_ptr(), job_id, status));
    }
    Ok(job_id)
}

fn destination(printer: Option<&CStr>) -> Result<Option<CString>, PdfExportError> {
    let mut dests: *mut CupsDest = null_mut();
    // SAFETY: writes only through the out-pointer we own.
    let count = unsafe { cupsGetDests(&mut dests) };
    if dests.is_null() {
        server_check()?;
        return Ok(None);
    }
    // SAFETY: reads CUPS' array; name and instance are null or C strings.
    let dest = unsafe {
        cupsGetDest(
            printer.map_or(null(), |name| name.as_ptr()),
            null(),
            count,
            dests,
        )
    };
    let name = if dest.is_null() {
        None
    } else {
        // SAFETY: dest is an entry of dests; its name is NUL-terminated.
        let ptr = unsafe { (*dest).name };
        if ptr.is_null() {
            None
        } else {
            // SAFETY: copied out before the array is freed below.
            Some(unsafe { CStr::from_ptr(ptr) }.to_owned())
        }
    };
    // SAFETY: dests is CUPS' array holding exactly count entries.
    unsafe { cupsFreeDests(count, dests) };
    Ok(name)
}

fn cancelled(name: *const c_char, job_id: i32, status: c_int) -> PdfExportError {
    // SAFETY: name still points at a valid C string for this call.
    unsafe { cupsCancelJob(name, job_id) };
    failed(status)
}

fn failed(status: c_int) -> PdfExportError {
    PdfExportError::with_status(ErrorKind::PrintFailed, i64::from(status))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_successful_ipp_status_accepts_the_job() {
        for status in [0x0000, 0x0001, 0x0002, 0x00ff] {
            assert!(accepted(status), "{status:#06x}");
        }
        for status in [-1, 0x0100, 0x0400, 0x0500] {
            assert!(!accepted(status), "{status:#06x}");
        }
    }

    #[test]
    fn an_empty_list_is_an_error_only_when_the_server_failed() {
        for status in [0x0000, IPP_STATUS_ERROR_NOT_FOUND] {
            assert!(!server_failed(status), "{status:#06x}");
        }
        for status in [0x0401, 0x0500, 0x0502] {
            assert!(server_failed(status), "{status:#06x}");
        }
    }
}
