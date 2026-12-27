use nsh_pdf_export::{HtmlOptions, PdfExport};
#[cfg(target_os = "windows")]
use {
    base64::{Engine as _, engine::general_purpose::STANDARD},
    lopdf::{Document, Object},
    nsh_pdf_export::PdfExportError,
    std::{io::Write as _, path::Path},
};

use crate::support::{Scratch, render, run};

#[test]
#[ignore = "needs a web view: WebKitGTK and a display on Linux, WebView2 on Windows"]
fn html_becomes_a_paginated_pdf() {
    let mut body: String = (1..=120).map(|row| format!("<p>row {row}</p>")).collect();
    body.push_str("<script>document.body.innerHTML = 'scripted'</script>");
    let options = HtmlOptions {
        padding_mm: Some(10.0),
        background_color: Some(String::from("#eeeeee")),
        base_url: None,
    };
    let bytes = run(PdfExport::with_default_backend().convert_html(&body, &options))
        .expect("this system can draw HTML");
    let scratch = Scratch::new("html");
    let (_, rendered) = render(&bytes, &scratch, "html");
    assert!(rendered.pages.len() > 1, "{:?}", rendered.pages);
    let (width, height) = rendered.pages[0];
    assert!(
        (width - 595.0).abs() < 3.0 && (height - 842.0).abs() < 3.0,
        "A4, not {width} by {height}"
    );
    let text = rendered.letters();
    assert!(text.contains("row1") && text.contains("row120"), "{text}");
    assert!(!text.contains("scripted"), "the page's script ran");
}

#[cfg(target_os = "windows")]
const INLINE_SIDE: u32 = 61;
#[cfg(target_os = "windows")]
const LOCAL_SIDE: u32 = 67;

#[cfg(target_os = "windows")]
fn bitmap(side: u32) -> Vec<u8> {
    let row = (side * 3).next_multiple_of(4);
    let size = 54 + row * side;
    let mut bytes = b"BM".to_vec();
    for field in [size, 0, 54, 40, side, side] {
        bytes.extend(field.to_le_bytes());
    }
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(24u16.to_le_bytes());
    bytes.resize(54, 0);
    bytes.extend((0..row * side).map(|at| (at % 251) as u8));
    bytes
}

#[cfg(target_os = "windows")]
fn image_widths(pdf: &[u8]) -> Vec<i64> {
    Document::load_mem(pdf)
        .expect("the document parses back")
        .objects
        .values()
        .filter_map(|object| object.as_stream().ok())
        .filter(|stream| {
            stream
                .dict
                .get(b"Subtype")
                .and_then(Object::as_name)
                .is_ok_and(|name| name == b"Image")
        })
        .filter_map(|stream| stream.dict.get(b"Width").and_then(Object::as_i64).ok())
        .collect()
}

#[cfg(target_os = "windows")]
fn address(path: &Path) -> String {
    path.to_str()
        .unwrap()
        .replace('\\', "/")
        .replace(' ', "%20")
}

#[cfg(target_os = "windows")]
fn window_station_is_interactive() -> bool {
    use windows::Win32::{
        Foundation::HANDLE,
        System::StationsAndDesktops::{
            GetProcessWindowStation, GetUserObjectInformationW, UOI_FLAGS, USEROBJECTFLAGS,
        },
        UI::WindowsAndMessaging::WSF_VISIBLE,
    };

    let mut flags = USEROBJECTFLAGS::default();
    // SAFETY: the station handle is the process's own, and the buffer is a USEROBJECTFLAGS of that size.
    unsafe {
        let station = GetProcessWindowStation().expect("every process has a window station");
        GetUserObjectInformationW(
            HANDLE(station.0),
            UOI_FLAGS,
            Some((&raw mut flags).cast()),
            size_of::<USEROBJECTFLAGS>() as u32,
            None,
        )
        .expect("the window station's flags can be read");
    }
    flags.dwFlags & WSF_VISIBLE as u32 != 0
}

#[cfg(target_os = "windows")]
fn has_no_desktop_for_webview2(error: &PdfExportError) -> bool {
    const INVALID_WINDOW_HANDLE: i64 = 0x8007_0578_u32 as i32 as i64;
    // why: WebView2 is unsupported without an interactive desktop, as over SSH; GitHub's runner must still draw.
    error.status() == Some(INVALID_WINDOW_HANDLE)
        && std::env::var_os("GITHUB_ACTIONS").is_none()
        && !window_station_is_interactive()
}

#[cfg(target_os = "windows")]
#[test]
fn html_text_gets_inline_images_and_no_local_or_share_files() {
    let scratch = Scratch::new("html-files");
    let local = scratch.join("local.bmp");
    std::fs::write(&local, bitmap(LOCAL_SIDE)).unwrap();
    let folder = address(local.parent().unwrap());
    let path = address(&local);
    let share = path.replacen(':', "$", 1);
    let inline = STANDARD.encode(bitmap(INLINE_SIDE));
    let inline = format!("<img src=\"data:image/bmp;base64,{inline}\">");
    let pages = [
        (
            format!(
                "{inline}<img src=\"file:///{path}\"><img src=\"file://127.0.0.1/{share}\">\
                 <div style=\"width:80px;height:80px;background:url('file:///{path}')\"></div>"
            ),
            None,
        ),
        (
            format!("{inline}<img src=\"local.bmp\">"),
            Some(format!("file:///{folder}/")),
        ),
    ];
    for (html, base_url) in pages {
        let options = HtmlOptions {
            background_color: Some(String::from("#ffffff")),
            base_url,
            ..HtmlOptions::default()
        };
        let bytes = match run(PdfExport::with_default_backend().convert_html(&html, &options)) {
            Ok(bytes) => bytes,
            Err(error) if has_no_desktop_for_webview2(&error) => {
                let _ = writeln!(
                    std::io::stderr(),
                    "NOT CHECKED: WebView2 cannot start without an interactive desktop"
                );
                return;
            }
            Err(error) => panic!("this system can draw HTML: {error:?}"),
        };
        let widths = image_widths(&bytes);
        assert!(widths.contains(&i64::from(INLINE_SIDE)), "{widths:?}");
        assert!(!widths.contains(&i64::from(LOCAL_SIDE)), "{widths:?}");
    }
}
