#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageText {
    pub lines: Vec<String>,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PdfSourceKind {
    #[default]
    Text,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PdfSource {
    pub kind: PdfSourceKind,
    pub title: String,
    pub pages: Vec<PageText>,
}

impl PdfSource {
    pub fn text(title: impl Into<String>, lines: Vec<String>) -> Self {
        Self {
            kind: PdfSourceKind::Text,
            title: title.into(),
            pages: vec![PageText { lines }],
        }
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageSize {
    A3,
    A4,
    A5,
    Letter,
    Legal,
    Tabloid,
    Custom { width_mm: f64, height_mm: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SizeMm {
    pub width_mm: f64,
    pub height_mm: f64,
}

pub fn system_default(locale: &str) -> PageSize {
    match locale {
        "en-US" => PageSize::Letter,
        _ => PageSize::A4,
    }
}

pub fn size_mm(page_size: &PageSize) -> SizeMm {
    let (width_mm, height_mm) = match *page_size {
        PageSize::A3 => (297.0, 420.0),
        PageSize::A4 => (210.0, 297.0),
        PageSize::A5 => (148.0, 210.0),
        PageSize::Letter => (215.9, 279.4),
        PageSize::Legal => (215.9, 355.6),
        PageSize::Tabloid => (279.4, 431.8),
        PageSize::Custom {
            width_mm,
            height_mm,
        } => (width_mm, height_mm),
    };
    SizeMm {
        width_mm,
        height_mm,
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExportOptions {
    pub page_size: Option<PageSize>,
    pub title: Option<String>,
    pub font: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HtmlOptions {
    pub padding_mm: Option<f64>,
    pub background_color: Option<String>,
    pub base_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PrintOptions {
    pub printer_name: Option<String>,
    pub job_name: Option<String>,
    pub copies: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_locale_picks_letter_only_for_the_us() {
        assert_eq!(system_default("en-US"), PageSize::Letter);
        for locale in ["en-GB", "de-DE", "fr", "ja-JP", "", "en-us"] {
            assert_eq!(system_default(locale), PageSize::A4, "locale {locale:?}");
        }
    }

    #[test]
    fn every_named_size_has_its_sides() {
        let sizes = [
            (PageSize::A3, 297.0, 420.0),
            (PageSize::A4, 210.0, 297.0),
            (PageSize::A5, 148.0, 210.0),
            (PageSize::Letter, 215.9, 279.4),
            (PageSize::Legal, 215.9, 355.6),
            (PageSize::Tabloid, 279.4, 431.8),
        ];
        for (page_size, width_mm, height_mm) in sizes {
            let size = size_mm(&page_size);
            assert_eq!(size.width_mm, width_mm, "the width of {page_size:?}");
            assert_eq!(size.height_mm, height_mm, "the height of {page_size:?}");
        }
    }

    #[test]
    fn a_custom_size_passes_through_unchanged() {
        let size = size_mm(&PageSize::Custom {
            width_mm: 100.5,
            height_mm: 200.25,
        });
        assert_eq!(
            size,
            SizeMm {
                width_mm: 100.5,
                height_mm: 200.25
            }
        );
    }

    #[test]
    fn a_text_source_starts_with_one_page() {
        let source = PdfSource::text("Report", vec!["Hello PDF".to_owned()]);
        assert_eq!(source.kind, PdfSourceKind::Text);
        assert_eq!(source.title, "Report");
        assert_eq!(source.pages.len(), 1);
        assert_eq!(source.pages[0].lines, vec!["Hello PDF".to_owned()]);
    }
}
