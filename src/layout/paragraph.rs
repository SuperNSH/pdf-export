use std::{collections::HashMap, ops::Range};

use krilla::text::{GlyphId, KrillaGlyph};
use unicode_bidi::{BidiInfo, Level};
use unicode_linebreak::linebreaks;
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

use super::fonts::{Face, Fonts};
use crate::error::{ErrorKind, PdfExportError};

pub(crate) struct Run {
    pub(crate) face: usize,
    pub(crate) x: f32,
    pub(crate) glyphs: Vec<KrillaGlyph>,
}

pub(crate) struct Line {
    pub(crate) paragraph: usize,
    pub(crate) runs: Vec<Run>,
    pub(crate) width: f32,
    pub(crate) right_to_left: bool,
}

#[derive(Clone)]
struct Item {
    range: Range<usize>,
    face: usize,
    level: Level,
    script: Script,
}

struct Paragraph<'a> {
    text: &'a str,
    bidi: BidiInfo<'a>,
    items: Vec<Item>,
    language: Option<&'static str>,
}

pub(crate) fn language_of(text: &str) -> Option<&'static str> {
    let mut han = false;
    for c in text.chars() {
        match c.script() {
            Script::Hiragana | Script::Katakana => return Some("ja"),
            Script::Hangul => return Some("ko"),
            Script::Han => han = true,
            _ => {}
        }
    }
    han.then_some("zh-CN")
}

fn is_real(script: Script) -> bool {
    !matches!(script, Script::Common | Script::Inherited | Script::Unknown)
}

fn resolve_scripts(clusters: &[&str]) -> Vec<Script> {
    let own: Vec<Option<Script>> = clusters
        .iter()
        .map(|cluster| cluster.chars().map(|c| c.script()).find(|s| is_real(*s)))
        .collect();
    let mut current = own
        .iter()
        .flatten()
        .next()
        .copied()
        .unwrap_or(Script::Latin);
    own.into_iter()
        .map(|script| {
            current = script.unwrap_or(current);
            current
        })
        .collect()
}

impl<'a> Paragraph<'a> {
    fn new(
        text: &'a str,
        fonts: &mut Fonts,
        language: Option<&'static str>,
    ) -> Result<Self, PdfExportError> {
        let bidi = BidiInfo::new(text, None);
        let clusters: Vec<&str> = text.graphemes(true).collect();
        let scripts = resolve_scripts(&clusters);
        let mut items: Vec<Item> = Vec::new();
        let mut start = 0;
        for (cluster, script) in clusters.iter().zip(scripts) {
            let end = start + cluster.len();
            let face = fonts.face_for(cluster, script, language)?;
            let level = bidi.levels[start];
            match items.last_mut() {
                Some(item) if item.face == face && item.level == level && item.script == script => {
                    item.range.end = end;
                }
                _ => items.push(Item {
                    range: start..end,
                    face,
                    level,
                    script,
                }),
            }
            start = end;
        }
        Ok(Self {
            text,
            bidi,
            items,
            language,
        })
    }

    fn shape(
        &self,
        face: &Face,
        shaper: &harfrust::ShaperFont,
        range: Range<usize>,
        level: Level,
        script: Script,
    ) -> Result<Vec<KrillaGlyph>, PdfExportError> {
        let mut buffer = harfrust::Buffer::new();
        buffer.push_str(&self.text[range.clone()]);
        buffer.set_direction(if level.is_rtl() {
            harfrust::Direction::RightToLeft
        } else {
            harfrust::Direction::LeftToRight
        });
        if let Ok(tag) = <[u8; 4]>::try_from(script.short_name().as_bytes()) {
            buffer.set_script(harfrust::Script::from_iso15924_tag(harfrust::Tag::new(
                &tag,
            )));
        }
        buffer.set_language(self.language.and_then(|tag| tag.parse().ok()));
        buffer.guess_segment_properties();
        harfrust::shape(shaper, &mut buffer, harfrust::ShapeOptions::new())
            .map_err(|_| PdfExportError::new(ErrorKind::Backend))?;
        let infos = buffer.glyph_infos();
        let mut starts: Vec<usize> = infos.iter().map(|info| info.cluster as usize).collect();
        starts.sort_unstable();
        starts.dedup();
        let length = range.len();
        let ends: HashMap<usize, usize> = starts
            .iter()
            .enumerate()
            .map(|(index, start)| (*start, starts.get(index + 1).copied().unwrap_or(length)))
            .collect();
        let em = face.units_per_em;
        infos
            .iter()
            .zip(buffer.glyph_positions())
            .map(|(info, position)| {
                let cluster = info.cluster as usize;
                let text_range = range.start + cluster..range.start + ends[&cluster];
                if info.glyph_id == 0
                    && self.text[text_range.clone()]
                        .chars()
                        .any(super::fonts::needs_glyph)
                {
                    return Err(PdfExportError::new(ErrorKind::GlyphMissing));
                }
                Ok(KrillaGlyph::new(
                    GlyphId::new(info.glyph_id),
                    position.x_advance as f32 / em,
                    position.x_offset as f32 / em,
                    position.y_offset as f32 / em,
                    position.y_advance as f32 / em,
                    text_range,
                    None,
                ))
            })
            .collect()
    }

    fn advances(&self, fonts: &Fonts, size: f32) -> Result<Vec<f32>, PdfExportError> {
        let mut advances = vec![0.0; self.text.len()];
        for item in &self.items {
            let face = fonts.face(item.face);
            let shaper = harfrust::ShaperFont::new(&face.shaper);
            for glyph in self.shape(face, &shaper, item.range.clone(), item.level, item.script)? {
                advances[glyph.text_range.start] += glyph.x_advance * size;
            }
        }
        Ok(advances)
    }

    fn line(
        &self,
        paragraph: usize,
        fonts: &Fonts,
        size: f32,
        range: Range<usize>,
    ) -> Result<Line, PdfExportError> {
        let right_to_left = self
            .bidi
            .paragraphs
            .first()
            .is_some_and(|p| p.level.is_rtl());
        let visible = range.start..range.start + self.text[range.clone()].trim_end().len();
        let mut line = Line {
            paragraph,
            runs: Vec::new(),
            width: 0.0,
            right_to_left,
        };
        if visible.is_empty() {
            return Ok(line);
        }
        let Some(info) = self.bidi.paragraphs.first() else {
            return Ok(line);
        };
        let (levels, runs) = self.bidi.visual_runs(info, visible);
        for run in runs {
            let level = levels[run.start];
            let mut parts: Vec<(&Item, Range<usize>)> = self
                .items
                .iter()
                .filter_map(|item| {
                    let start = item.range.start.max(run.start);
                    let end = item.range.end.min(run.end);
                    (start < end).then_some((item, start..end))
                })
                .collect();
            if level.is_rtl() {
                parts.reverse();
            }
            for (item, part) in parts {
                let face = fonts.face(item.face);
                let shaper = harfrust::ShaperFont::new(&face.shaper);
                let glyphs = self.shape(face, &shaper, part, level, item.script)?;
                let width: f32 = glyphs.iter().map(|glyph| glyph.x_advance * size).sum();
                line.runs.push(Run {
                    face: item.face,
                    x: line.width,
                    glyphs,
                });
                line.width += width;
            }
        }
        Ok(line)
    }
}

pub(crate) fn wrap(
    paragraph: usize,
    text: &str,
    fonts: &mut Fonts,
    language: Option<&'static str>,
    size: f32,
    max_width: f32,
    lines: &mut Vec<Line>,
) -> Result<(), PdfExportError> {
    let shaped = Paragraph::new(text, fonts, language)?;
    let whole = shaped.line(paragraph, fonts, size, 0..text.len())?;
    if whole.width <= max_width {
        lines.push(whole);
        return Ok(());
    }
    let advances = shaped.advances(fonts, size)?;
    let bounds: Vec<usize> = text
        .grapheme_indices(true)
        .map(|(index, _)| index)
        .chain([text.len()])
        .collect();
    let mut breaks = vec![false; text.len() + 1];
    for (index, _) in linebreaks(text) {
        breaks[index] = true;
    }
    let mut first = 0;
    while first + 1 < bounds.len() {
        let mut width = 0.0;
        let mut last_break = None;
        let mut next = first;
        while next + 1 < bounds.len() {
            let cluster = bounds[next]..bounds[next + 1];
            width += advances[cluster.clone()].iter().sum::<f32>();
            let blank = text[cluster.clone()].chars().all(char::is_whitespace);
            if !blank && width > max_width && next > first {
                break;
            }
            next += 1;
            if breaks[cluster.end] {
                last_break = Some(next);
            }
        }
        let mut end = if next + 1 < bounds.len() {
            last_break.unwrap_or(next)
        } else {
            next
        };
        let mut line = shaped.line(paragraph, fonts, size, bounds[first]..bounds[end])?;
        while line.width > max_width && end > first + 1 {
            end -= 1;
            line = shaped.line(paragraph, fonts, size, bounds[first]..bounds[end])?;
        }
        lines.push(line);
        first = end;
        while first + 1 < bounds.len()
            && text[bounds[first]..bounds[first + 1]]
                .chars()
                .all(char::is_whitespace)
        {
            first += 1;
        }
    }
    Ok(())
}
