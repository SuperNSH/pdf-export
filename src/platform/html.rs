use crate::error::{ErrorKind, PdfExportError};
use crate::options::HtmlOptions;

#[cfg(not(target_os = "android"))]
pub(crate) const PAGE_WIDTH_PT: f64 = 210.0 * 72.0 / 25.4;
#[cfg(not(target_os = "android"))]
pub(crate) const PAGE_HEIGHT_PT: f64 = 297.0 * 72.0 / 25.4;
const DEFAULT_MARGIN_MM: f64 = 15.0;
const MAX_MARGIN_MM: f64 = 90.0;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Page {
    pub(crate) html: String,
    pub(crate) margin_pt: f64,
    pub(crate) base_url: Option<String>,
}

pub(crate) fn prepare(html: &str, options: &HtmlOptions) -> Result<Page, PdfExportError> {
    let invalid = || PdfExportError::new(ErrorKind::InvalidArgument);
    let margin = options.padding_mm.unwrap_or(DEFAULT_MARGIN_MM);
    if !(0.0..=MAX_MARGIN_MM).contains(&margin) {
        return Err(invalid());
    }
    let html = match options.background_color.as_deref() {
        None => html.to_owned(),
        Some(color) if is_css_color(color) => format!(
            "{html}<style>html,body{{background:{color}!important;\
             -webkit-print-color-adjust:exact;print-color-adjust:exact}}</style>"
        ),
        Some(_) => return Err(invalid()),
    };
    Ok(Page {
        html,
        margin_pt: margin * 72.0 / 25.4,
        base_url: options.base_url.clone(),
    })
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn with_base(html: &str, base_url: Option<&str>) -> String {
    let Some(base_url) = base_url else {
        return html.to_owned();
    };
    let href = base_url
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;");
    let start = html.len() - html.trim_start().len();
    let doctype = html
        .get(start..start + 9)
        .is_some_and(|head| head.eq_ignore_ascii_case("<!doctype"));
    let at = if doctype {
        html.find('>').map_or(0, |end| end + 1)
    } else {
        0
    };
    format!("{}<base href=\"{href}\">{}", &html[..at], &html[at..])
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn file_url(path: &std::path::Path) -> String {
    use std::fmt::Write as _;
    let mut url = String::from("file:///");
    for byte in path.to_string_lossy().trim_start_matches('/').bytes() {
        match byte {
            b'\\' => url.push('/'),
            byte if byte.is_ascii_alphanumeric() || b"/:.-_~".contains(&byte) => {
                url.push(char::from(byte));
            }
            byte => {
                let _ = write!(url, "%{byte:02X}");
            }
        }
    }
    url
}

fn is_css_color(color: &str) -> bool {
    !color.trim().is_empty()
        && color
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " #(),.%-/".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_leave_the_html_alone() {
        let page = prepare("<p>a</p>", &HtmlOptions::default()).unwrap();
        assert_eq!(page.html, "<p>a</p>");
        assert_eq!(page.margin_pt, 15.0 * 72.0 / 25.4);
        assert_eq!(page.base_url, None);
    }

    #[test]
    fn a_background_colour_is_added_as_a_style() {
        let options = HtmlOptions {
            background_color: Some("rgb(1, 2, 3)".to_owned()),
            ..HtmlOptions::default()
        };
        let page = prepare("<p>a</p>", &options).unwrap();
        assert!(page.html.starts_with("<p>a</p><style>"));
        assert!(page.html.contains("background:rgb(1, 2, 3)!important"));
    }

    #[test]
    fn a_base_address_goes_after_the_doctype() {
        assert_eq!(with_base("<p>a</p>", None), "<p>a</p>");
        assert_eq!(
            with_base("<p>a</p>", Some("https://example.com/\"<")),
            "<base href=\"https://example.com/&quot;&lt;\"><p>a</p>"
        );
        assert_eq!(
            with_base(" <!DOCTYPE html><p>a</p>", Some("x/")),
            " <!DOCTYPE html><base href=\"x/\"><p>a</p>"
        );
        assert_eq!(with_base("é", Some("x/")), "<base href=\"x/\">é");
    }

    #[test]
    fn a_path_becomes_a_file_address() {
        let path = std::path::Path::new("C:\\Temp\\a b#1\\é.html");
        assert_eq!(file_url(path), "file:///C:/Temp/a%20b%231/%C3%A9.html");
        assert_eq!(
            file_url(std::path::Path::new("/tmp/page.html")),
            "file:///tmp/page.html"
        );
    }

    #[test]
    fn options_that_would_break_the_page_are_refused() {
        for padding_mm in [-1.0, 90.5, f64::NAN, f64::INFINITY] {
            let options = HtmlOptions {
                padding_mm: Some(padding_mm),
                ..HtmlOptions::default()
            };
            assert_eq!(
                prepare("a", &options).unwrap_err().kind(),
                ErrorKind::InvalidArgument,
                "{padding_mm}"
            );
        }
        for color in ["", "red}body{display:none", "</style><script>"] {
            let options = HtmlOptions {
                background_color: Some(color.to_owned()),
                ..HtmlOptions::default()
            };
            assert_eq!(
                prepare("a", &options).unwrap_err().kind(),
                ErrorKind::InvalidArgument,
                "{color}"
            );
        }
    }
}
