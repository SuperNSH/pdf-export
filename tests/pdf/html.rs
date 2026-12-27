use nsh_pdf_export::{HtmlOptions, PdfExport};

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
