use windows::Win32::Foundation::{ERROR_INVALID_NAME, ERROR_INVALID_PRINTER_NAME};
use windows::Win32::Graphics::Printing::{
    ClosePrinter, EnumPrintersW, GetDefaultPrinterW, OpenPrinterW, PRINTER_ENUM_CONNECTIONS,
    PRINTER_ENUM_LOCAL, PRINTER_HANDLE, PRINTER_INFO_4W,
};
use windows::core::{Error as WindowsError, HRESULT, HSTRING, PCWSTR, PWSTR};

use crate::backend::Printer;
use crate::error::{ErrorKind, PdfExportError};

const LEVEL_4: u32 = 4;
const ENUMERATION_CAP: usize = 1024 * 1024;
const DEFAULT_NAME_CAP: usize = ENUMERATION_CAP / 2;

pub(super) fn chosen(printer: Option<&str>) -> Result<String, PdfExportError> {
    let printer = match printer {
        Some(name) => name.to_string(),
        None => default_printer()?,
    };
    let mut handle = PRINTER_HANDLE::default();
    // SAFETY: writes only through the out-pointer we own.
    match unsafe { OpenPrinterW(&HSTRING::from(printer.as_str()), &mut handle, None) } {
        Ok(()) => {
            // SAFETY: the handle came from OpenPrinterW and closes exactly once, here.
            let _ = unsafe { ClosePrinter(handle) };
            Ok(printer)
        }
        Err(e)
            if e.code() == HRESULT::from_win32(ERROR_INVALID_NAME.0)
                || e.code() == HRESULT::from_win32(ERROR_INVALID_PRINTER_NAME.0) =>
        {
            Err(PdfExportError::new(ErrorKind::NoPrinter))
        }
        Err(e) => Err(PdfExportError::with_status(
            ErrorKind::PrintFailed,
            i64::from(e.code().0),
        )),
    }
}

pub(super) fn list() -> Result<Vec<Printer>, PdfExportError> {
    let default = default_printer().ok();
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let mut needed = 0u32;
    let mut returned = 0u32;
    // SAFETY: the probe passes no buffer, so the spooler only sizes; both out-pointers are ours.
    let probe = unsafe {
        EnumPrintersW(
            flags,
            PCWSTR::null(),
            LEVEL_4,
            None,
            &mut needed,
            &mut returned,
        )
    };
    if needed == 0 {
        return match probe {
            Ok(()) => Ok(Vec::new()),
            Err(e) => Err(backend(e)),
        };
    }
    let size = needed as usize;
    if size > ENUMERATION_CAP {
        return Err(PdfExportError::new(ErrorKind::Backend));
    }
    let mut buffer = vec![0u8; size];
    let mut returned = 0u32;
    // SAFETY: `buffer` holds the `needed` bytes the probe asked for; the spooler fills it.
    unsafe {
        EnumPrintersW(
            flags,
            PCWSTR::null(),
            LEVEL_4,
            Some(&mut buffer),
            &mut needed,
            &mut returned,
        )
    }
    .map_err(backend)?;

    let stride = std::mem::size_of::<PRINTER_INFO_4W>();
    let count = returned as usize;
    if count.saturating_mul(stride) > buffer.len() {
        return Err(PdfExportError::new(ErrorKind::Backend));
    }
    let mut printers = Vec::with_capacity(count);
    for index in 0..count {
        // SAFETY: the offset stays inside the buffer, and read_unaligned
        let info = unsafe {
            buffer
                .as_ptr()
                .add(index * stride)
                .cast::<PRINTER_INFO_4W>()
                .read_unaligned()
        };
        if info.pPrinterName.0.is_null() {
            continue;
        }
        // SAFETY: the spooler NUL-terminates the names it wrote into our buffer.
        let name = unsafe { info.pPrinterName.to_string() }.unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let is_default = default.as_deref() == Some(name.as_str());
        printers.push(Printer { name, is_default });
    }
    Ok(printers)
}

fn default_printer() -> Result<String, PdfExportError> {
    let mut len = 0u32;
    // SAFETY: the probe passes no buffer, so only our out-pointer is touched.
    let probed = unsafe { GetDefaultPrinterW(None, &mut len) };
    if !probed.as_bool() && len == 0 {
        return Err(PdfExportError::new(ErrorKind::NoPrinter));
    }
    if len as usize > DEFAULT_NAME_CAP {
        return Err(backend(WindowsError::from_thread()));
    }
    let mut buffer = vec![0u16; len as usize];
    // SAFETY: `buffer` holds the `len` wide characters the probe asked for.
    let filled =
        unsafe { GetDefaultPrinterW(Some(PWSTR::from_raw(buffer.as_mut_ptr())), &mut len) };
    if !filled.as_bool() {
        return Err(PdfExportError::new(ErrorKind::NoPrinter));
    }
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let name = String::from_utf16_lossy(&buffer[..end]);
    if name.is_empty() {
        return Err(PdfExportError::new(ErrorKind::NoPrinter));
    }
    Ok(name)
}

fn backend(error: WindowsError) -> PdfExportError {
    PdfExportError::with_status(ErrorKind::Backend, i64::from(error.code().0))
}
