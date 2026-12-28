mod fonts;
mod paragraph;

use krilla::{Document, geom::Point, metadata::Metadata, page::PageSettings, paint::Fill};

use crate::{
    error::{ErrorKind, PdfExportError},
    options::{ExportOptions, PageSize, PdfSource, size_mm},
};
use fonts::Fonts;
use paragraph::Line;

pub(crate) const FONT_SIZE_PT: f32 = 12.0;
pub(crate) const LEADING_PT: f32 = 16.8;
pub(crate) const MARGIN_MM: f64 = 15.0;
const PT_PER_MM: f64 = 72.0 / 25.4;
const TAB: &str = "    ";

pub(crate) fn mm_to_pt(mm: f64) -> f32 {
    (mm * PT_PER_MM) as f32
}

fn hard_lines(line: &str) -> impl Iterator<Item = String> + '_ {
    line.split("\r\n")
        .flat_map(|part| {
            part.split([
                '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
            ])
        })
        .map(|part| part.replace('\t', TAB))
}

pub(crate) fn render(
    source: &PdfSource,
    options: &ExportOptions,
    font: &[u8],
) -> Result<Vec<u8>, PdfExportError> {
    let mut fonts = Fonts::new(font)?;
    let size = size_mm(&options.page_size.unwrap_or(PageSize::A4));
    let width = mm_to_pt(size.width_mm);
    let height = mm_to_pt(size.height_mm);
    let margin = mm_to_pt(MARGIN_MM.min(size.width_mm.min(size.height_mm) * 0.1));
    let max_width = width - 2.0 * margin;
    let per_page = (((height - 2.0 * margin) / LEADING_PT) as usize).max(1);
    let settings = PageSettings::from_wh(width, height)
        .ok_or_else(|| PdfExportError::new(ErrorKind::InvalidArgument))?;

    let document_language = paragraph::language_of(
        &source
            .pages
            .iter()
            .flat_map(|page| page.lines.iter().map(String::as_str))
            .collect::<String>(),
    );

    let mut document = Document::new();
    let title = options.title.as_deref().unwrap_or(&source.title);
    document.set_metadata(Metadata::new().title(title.to_owned()));
    for page in &source.pages {
        let texts: Vec<String> = page
            .lines
            .iter()
            .flat_map(|line| hard_lines(line))
            .collect();
        let mut lines: Vec<Line> = Vec::new();
        for (index, text) in texts.iter().enumerate() {
            let language = paragraph::language_of(text).or(document_language);
            paragraph::wrap(
                index,
                text,
                &mut fonts,
                language,
                FONT_SIZE_PT,
                max_width,
                &mut lines,
            )?;
        }
        let mut chunks: Vec<&[Line]> = lines.chunks(per_page).collect();
        if chunks.is_empty() {
            chunks.push(&[]);
        }
        for chunk in chunks {
            let mut output = document.start_page_with(settings.clone());
            let mut surface = output.surface();
            surface.set_fill(Some(Fill::default()));
            for (row, line) in chunk.iter().enumerate() {
                let baseline = margin + LEADING_PT * (row as f32 + 1.0);
                let left = if line.right_to_left {
                    width - margin - line.width
                } else {
                    margin
                };
                for run in &line.runs {
                    surface.draw_glyphs(
                        Point::from_xy(left + run.x, baseline),
                        &run.glyphs,
                        fonts.face(run.face).draw.clone(),
                        &texts[line.paragraph],
                        FONT_SIZE_PT,
                        false,
                    );
                }
            }
            surface.finish();
            output.finish();
        }
    }
    document
        .finish()
        .map_err(|_| PdfExportError::new(ErrorKind::Backend))
}
