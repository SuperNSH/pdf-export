use std::{
    future::Future,
    path::{Path, PathBuf},
    process::Command,
};

use nsh_pdf_export::{ExportOptions, PageText, PdfExport, PdfExportError, PdfSource};

pub fn run<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

pub fn pages(pages: &[Vec<String>]) -> PdfSource {
    PdfSource {
        title: String::from("Report"),
        pages: pages
            .iter()
            .map(|lines| PageText {
                lines: lines.clone(),
            })
            .collect(),
        ..PdfSource::default()
    }
}

pub fn create(source: &PdfSource) -> Result<Vec<u8>, PdfExportError> {
    run(PdfExport::with_default_backend().create_pdf(source, &ExportOptions::default()))
}

pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nsh-pdf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tool(name: &str, args: &[&str]) -> Vec<u8> {
    let output = Command::new(name)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("{name} from poppler must be installed: {error}"));
    assert!(
        output.status.success(),
        "{name} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

#[derive(Debug)]
pub struct Word {
    pub page: usize,
    pub x_min: f32,
    pub y_min: f32,
    pub x_max: f32,
    pub y_max: f32,
    pub text: String,
}

#[derive(Debug)]
pub struct Rendered {
    pub pages: Vec<(f32, f32)>,
    pub words: Vec<Word>,
    pub text: String,
}

impl Rendered {
    pub fn letters(&self) -> String {
        letters(&self.text)
    }
}

pub fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect()
}

fn attribute(line: &str, name: &str) -> f32 {
    let start = line.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
    let end = line[start..].find('"').unwrap() + start;
    line[start..end].parse().unwrap()
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

pub fn read(pdf: &Path) -> Rendered {
    let pdf = pdf.to_str().unwrap();
    let boxes =
        String::from_utf8(tool("pdftotext", &["-enc", "UTF-8", "-bbox", pdf, "-"])).unwrap();
    let mut pages = Vec::new();
    let mut words = Vec::new();
    for line in boxes.lines().map(str::trim) {
        if line.starts_with("<page ") {
            pages.push((attribute(line, "width"), attribute(line, "height")));
        } else if line.starts_with("<word ") {
            let start = line.find('>').unwrap() + 1;
            let end = line.rfind("</word>").unwrap();
            words.push(Word {
                page: pages.len(),
                x_min: attribute(line, "xMin"),
                y_min: attribute(line, "yMin"),
                x_max: attribute(line, "xMax"),
                y_max: attribute(line, "yMax"),
                text: unescape(&line[start..end]),
            });
        }
    }
    let text = String::from_utf8(tool("pdftotext", &["-enc", "UTF-8", pdf, "-"])).unwrap();
    Rendered { pages, words, text }
}

pub fn render(bytes: &[u8], scratch: &Scratch, name: &str) -> (PathBuf, Rendered) {
    let pdf = scratch.join(&format!("{name}.pdf"));
    std::fs::write(&pdf, bytes).unwrap();
    let rendered = read(&pdf);
    (pdf, rendered)
}

pub struct Gray {
    pub width: usize,
    pub pixels: Vec<u8>,
}

impl Gray {
    pub fn ink(&self, x_min: f32, y_min: f32, x_max: f32, y_max: f32) -> usize {
        let height = self.pixels.len() / self.width;
        let clamp = |value: f32, limit: usize| (value.max(0.0) as usize).min(limit);
        let mut dark = 0;
        for y in clamp(y_min, height)..clamp(y_max.ceil(), height) {
            for x in clamp(x_min, self.width)..clamp(x_max.ceil(), self.width) {
                if self.pixels[y * self.width + x] < 160 {
                    dark += 1;
                }
            }
        }
        dark
    }
}

pub fn gray(pdf: &Path, page: usize, scratch: &Scratch) -> Gray {
    let prefix = scratch.join(&format!("page-{page}"));
    let number = page.to_string();
    tool(
        "pdftoppm",
        &[
            "-gray",
            "-r",
            "72",
            "-f",
            &number,
            "-l",
            &number,
            "-singlefile",
            pdf.to_str().unwrap(),
            prefix.to_str().unwrap(),
        ],
    );
    let bytes = std::fs::read(prefix.with_extension("pgm")).unwrap();
    let mut fields = Vec::new();
    let mut at = 0;
    while fields.len() < 4 {
        while bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        while !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        fields.push(std::str::from_utf8(&bytes[start..at]).unwrap().to_owned());
    }
    assert_eq!(fields[0], "P5");
    Gray {
        width: fields[1].parse().unwrap(),
        pixels: bytes[at + 1..].to_vec(),
    }
}
