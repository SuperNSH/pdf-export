use std::mem::size_of;

use windows::{
    Data::Pdf::{PdfDocument, PdfPage, PdfPageRenderOptions},
    Graphics::Imaging::BitmapEncoder,
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    Win32::{
        Foundation::{ERROR_CANCELLED, GetLastError},
        Graphics::Gdi::{
            BITMAPINFO, CreateDCW, DIB_RGB_COLORS, DeleteDC, GetDeviceCaps, HALFTONE, HDC,
            LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY,
            PHYSICALWIDTH, SRCCOPY, SetStretchBltMode, StretchDIBits,
        },
        Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage},
        System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    },
    core::{Error as WindowsError, HSTRING, PCWSTR, w},
};

use super::spool;
use crate::error::{ErrorKind, PdfExportError};

const DEFAULT_JOB_NAME: &str = "PDF document";
const RENDER_DPI: f32 = 300.0;
const POINTS_PER_INCH: f32 = 96.0;

struct Apartment;

impl Apartment {
    fn enter() -> Result<Self, PdfExportError> {
        // SAFETY: initializes WinRT for this thread, balanced by Drop.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(failed)?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: balances the RoInitialize above on the same thread.
        unsafe { RoUninitialize() };
    }
}

struct Device(HDC);

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: the context came from CreateDCW and is deleted exactly once.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

pub(super) fn print(
    pdf: &[u8],
    printer: Option<&str>,
    job_name: Option<&str>,
    copies: u32,
) -> Result<i32, PdfExportError> {
    if pdf.is_empty() {
        return Err(PdfExportError::new(ErrorKind::InvalidArgument));
    }
    let _apartment = Apartment::enter()?;
    let document = load(pdf).map_err(|_| PdfExportError::new(ErrorKind::InvalidArgument))?;
    let pages = document.PageCount().map_err(failed)?;
    let printer = HSTRING::from(spool::chosen(printer)?);
    // SAFETY: both names are NUL-terminated and outlive the call.
    let device = Device(unsafe { CreateDCW(w!("WINSPOOL"), &printer, PCWSTR::null(), None) });
    if device.0.is_invalid() {
        return Err(failed(WindowsError::from_thread()));
    }
    let title = HSTRING::from(job_name.unwrap_or(DEFAULT_JOB_NAME));
    let info = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(title.as_ptr()),
        ..DOCINFOW::default()
    };
    // SAFETY: the device context is valid and info points at a live string.
    let job = unsafe { StartDocW(device.0, &info) };
    if job <= 0 {
        // SAFETY: reads this thread's last error.
        if unsafe { GetLastError() } == ERROR_CANCELLED {
            return Err(PdfExportError::new(ErrorKind::Cancelled));
        }
        return Err(failed(WindowsError::from_thread()));
    }
    let drawn = (0..copies)
        .flat_map(|_| 0..pages)
        .try_for_each(|index| draw(device.0, &document.GetPage(index).map_err(failed)?));
    if let Err(error) = drawn {
        // SAFETY: the document was started on this context.
        unsafe { AbortDoc(device.0) };
        return Err(error);
    }
    // SAFETY: the document was started on this context.
    if unsafe { EndDoc(device.0) } <= 0 {
        return Err(failed(WindowsError::from_thread()));
    }
    Ok(job)
}

fn load(pdf: &[u8]) -> windows::core::Result<PdfDocument> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(pdf)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    PdfDocument::LoadFromStreamAsync(&stream)?.join()
}

fn render(page: &PdfPage, width: u32, height: u32) -> windows::core::Result<Vec<u8>> {
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth(width)?;
    options.SetDestinationHeight(height)?;
    options.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?;
    let stream = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&stream, &options)?
        .join()?;
    let size = u32::try_from(stream.Size()?).unwrap_or(u32::MAX);
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

struct Dib<'a> {
    header: Vec<u32>,
    pixels: &'a [u8],
    width: i32,
    height: i32,
}

fn dib(file: &[u8]) -> Option<Dib<'_>> {
    let word = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    if file.get(..2)? != b"BM" {
        return None;
    }
    let start = word(10)? as usize;
    let header = file
        .get(14..start)?
        .chunks(4)
        .map(|chunk| {
            let mut bytes = [0; 4];
            bytes[..chunk.len()].copy_from_slice(chunk);
            u32::from_ne_bytes(bytes)
        })
        .collect::<Vec<_>>();
    if header.len() < 10 {
        return None;
    }
    let width = i32::try_from(word(18)?).ok()?;
    let height = i32::try_from((word(22)? as i32).unsigned_abs()).ok()?;
    let bits = u32::from(u16::from_le_bytes(file.get(28..30)?.try_into().ok()?));
    let stride = (width as usize).checked_mul(bits as usize)?.div_ceil(32) * 4;
    let pixels = file.get(start..)?;
    (pixels.len() >= stride.checked_mul(height as usize)?).then_some(Dib {
        header,
        pixels,
        width,
        height,
    })
}

fn draw(device: HDC, page: &PdfPage) -> Result<(), PdfExportError> {
    let size = page.Size().map_err(failed)?;
    let (wide, tall) = (size.Width / POINTS_PER_INCH, size.Height / POINTS_PER_INCH);
    // SAFETY: reads properties of a valid device context.
    let cap = |index| unsafe { GetDeviceCaps(Some(device), index) } as f32;
    let (paper_width, paper_height) = (cap(PHYSICALWIDTH), cap(PHYSICALHEIGHT));
    let (mut width, mut height) = (wide * cap(LOGPIXELSX), tall * cap(LOGPIXELSY));
    if paper_width > 0.0 && paper_height > 0.0 {
        let scale = (paper_width / width).min(paper_height / height).min(1.0);
        width *= scale;
        height *= scale;
    }
    let left = (paper_width - width) / 2.0 - cap(PHYSICALOFFSETX);
    let top = (paper_height - height) / 2.0 - cap(PHYSICALOFFSETY);
    let dpi = cap(LOGPIXELSX).min(RENDER_DPI);
    let bitmap = render(
        page,
        (wide * dpi).round() as u32,
        (tall * dpi).round() as u32,
    )
    .map_err(failed)?;
    let image = dib(&bitmap).ok_or_else(|| PdfExportError::new(ErrorKind::PrintFailed))?;
    // SAFETY: the context is valid and a document is open on it.
    if unsafe { StartPage(device) } <= 0 {
        return Err(failed(WindowsError::from_thread()));
    }
    // SAFETY: the header and pixels were length-checked against the bitmap's own size.
    let lines = unsafe {
        SetStretchBltMode(device, HALFTONE);
        StretchDIBits(
            device,
            left.round() as i32,
            top.round() as i32,
            width.round() as i32,
            height.round() as i32,
            0,
            0,
            image.width,
            image.height,
            Some(image.pixels.as_ptr().cast()),
            image.header.as_ptr().cast::<BITMAPINFO>(),
            DIB_RGB_COLORS,
            SRCCOPY,
        )
    };
    // SAFETY: a page was started on this context.
    let ended = unsafe { EndPage(device) };
    if lines <= 0 || ended <= 0 {
        return Err(failed(WindowsError::from_thread()));
    }
    Ok(())
}

fn failed(error: WindowsError) -> PdfExportError {
    PdfExportError::with_status(ErrorKind::PrintFailed, i64::from(error.code().0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bitmap(width: u32, height: i32, pixels: usize) -> Vec<u8> {
        let mut file = b"BM".to_vec();
        file.extend([0; 8]);
        file.extend(54u32.to_le_bytes());
        file.extend(40u32.to_le_bytes());
        file.extend(width.to_le_bytes());
        file.extend(height.to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(32u16.to_le_bytes());
        file.extend([0; 24]);
        file.extend(vec![0; pixels]);
        file
    }

    #[test]
    fn a_bitmap_is_read_only_when_its_pixels_are_all_there() {
        let file = bitmap(2, -2, 16);
        let image = dib(&file).expect("a whole bitmap");
        assert_eq!((image.width, image.height, image.pixels.len()), (2, 2, 16));
        assert!(dib(&bitmap(2, 2, 15)).is_none());
        assert!(dib(b"not a bitmap").is_none());
    }

    #[test]
    fn bytes_that_are_not_a_pdf_never_reach_a_printer() {
        let error = print(b"not a pdf", None, None, 1).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidArgument);
    }
}
