use crate::support::{Rendered, Scratch, create, gray, letters, pages, render};

const MARGIN_PT: f32 = 42.5;

fn lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

fn assert_inside_margins(rendered: &Rendered) {
    for word in &rendered.words {
        let (width, height) = rendered.pages[word.page - 1];
        assert!(
            word.x_min >= MARGIN_PT - 1.0 && word.x_max <= width - MARGIN_PT + 1.0,
            "{word:?} leaves the side margins of a {width}pt page"
        );
        assert!(
            word.y_min >= MARGIN_PT - 8.0 && word.y_max <= height - MARGIN_PT + 8.0,
            "{word:?} leaves the top or bottom margin of a {height}pt page"
        );
    }
}

#[test]
#[ignore = "needs poppler"]
fn every_line_of_a_page_is_on_the_page() {
    let scratch = Scratch::new("lines");
    let bytes = create(&pages(&[lines(&["alpha", "bravo", "charlie", "delta"])])).unwrap();
    let (_, rendered) = render(&bytes, &scratch, "lines");
    let tops: Vec<f32> = ["alpha", "bravo", "charlie", "delta"]
        .iter()
        .map(|expected| {
            rendered
                .words
                .iter()
                .find(|word| word.text == *expected)
                .unwrap_or_else(|| panic!("{expected} is not on the page: {:?}", rendered.words))
                .y_min
        })
        .collect();
    for pair in tops.windows(2) {
        assert!(
            (pair[1] - pair[0] - 16.8).abs() < 0.5,
            "lines sit one leading apart, got {tops:?}"
        );
    }
    assert_inside_margins(&rendered);
}

#[test]
#[ignore = "needs poppler"]
fn a_long_line_wraps_inside_the_margins() {
    let scratch = Scratch::new("wrap");
    let long = (0..120)
        .map(|index| format!("word{index}"))
        .collect::<Vec<_>>()
        .join(" ");
    let unbroken = "x".repeat(300);
    let bytes = create(&pages(&[vec![long.clone(), unbroken.clone()]])).unwrap();
    let (_, rendered) = render(&bytes, &scratch, "wrap");
    assert_inside_margins(&rendered);
    assert_eq!(rendered.letters(), letters(&format!("{long}{unbroken}")));
}

#[test]
#[ignore = "needs poppler"]
fn lines_past_the_bottom_go_to_new_pages() {
    let scratch = Scratch::new("paginate");
    let many: Vec<String> = (0..100).map(|index| format!("line{index}")).collect();
    let bytes = create(&pages(&[many.clone(), lines(&["last"])])).unwrap();
    let (_, rendered) = render(&bytes, &scratch, "paginate");
    assert_eq!(rendered.pages.len(), 4, "100 lines need three A4 pages");
    assert_inside_margins(&rendered);
    assert_eq!(
        rendered.letters(),
        letters(&format!("{}last", many.concat()))
    );
    assert_eq!(
        rendered
            .words
            .iter()
            .find(|w| w.text == "last")
            .unwrap()
            .page,
        4
    );
}

#[test]
#[ignore = "needs poppler and system fonts"]
fn arabic_hebrew_devanagari_and_cjk_are_drawn_and_extractable() {
    let scratch = Scratch::new("scripts");
    let samples = [
        "مرحبا بكم",
        "שלום עולם",
        "नमस्ते दुनिया",
        "中文排版测试",
        "日本語のテキスト",
        "한국어 문장",
        "Ελληνικά Кириллица",
    ];
    for (index, sample) in samples.iter().enumerate() {
        let bytes = create(&pages(&[vec![(*sample).to_owned()]]))
            .unwrap_or_else(|error| panic!("{sample}: {}", error.code()));
        let (pdf, rendered) = render(&bytes, &scratch, &format!("script-{index}"));
        assert!(!rendered.words.is_empty(), "{sample} drew no words");
        let image = gray(&pdf, 1, &scratch);
        for word in &rendered.words {
            assert!(
                image.ink(word.x_min, word.y_min, word.x_max, word.y_max) > 5,
                "{word:?} of {sample} has no visible ink"
            );
        }
        assert_inside_margins(&rendered);
        let extracted = rendered.letters();
        for word in sample.split(' ') {
            let reversed: String = word.chars().rev().collect();
            assert!(
                extracted.contains(word) || extracted.contains(&reversed),
                "{word} is not in the extracted text {extracted:?}"
            );
        }
    }
}

#[test]
#[ignore = "needs poppler and system fonts"]
fn a_long_run_of_each_script_wraps_inside_the_margins() {
    let scratch = Scratch::new("script-wrap");
    let source = pages(&[vec![
        "مرحبا بكم ".repeat(40),
        "שלום עולם ".repeat(40),
        "नमस्ते दुनिया ".repeat(40),
        "中文排版测试".repeat(40),
    ]]);
    let bytes = create(&source).unwrap();
    let (_, rendered) = render(&bytes, &scratch, "script-wrap");
    assert_inside_margins(&rendered);
}
