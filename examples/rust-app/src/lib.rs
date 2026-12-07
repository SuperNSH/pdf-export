use nsh_base::theme;
use nsh_core::element::desktop::window;
use nsh_core::prelude::*;
use nsh_pdf_export::{ExportOptions, PdfExport, PdfSource};

#[native_module("rust-app/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    window()
        .id("main")
        .content(|| screen(PdfExport::with_default_backend()))
}

pub fn screen(export: PdfExport) -> impl IntoElement {
    let owner = Owner::current();
    let status = signal("idle".to_owned());
    let inflight = stored(None::<Spawned<()>>);

    let create = {
        move || {
            let export = export.clone();
            status.set("creating".to_owned());
            let task = owner.run(|| {
                spawn(async move {
                    let source = PdfSource::text(
                        "nsh-pdf-export",
                        vec!["Hello PDF".to_owned(), "Second line".to_owned()],
                    );
                    match export.create_pdf(&source, &ExportOptions::default()).await {
                        Ok(bytes) => status.set(format!("created {} bytes", bytes.len())),
                        Err(error) => status.set(error.code().to_owned()),
                    }
                })
            });
            drop(inflight.replace(Some(task)));
        }
    };

    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_6()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .child(text("nsh-pdf-export"))
        .child(text(move || status.get()))
        .child(
            view()
                .test_id("create")
                .role(AccessibilityRole::Button)
                .label("Create")
                .on_press(create)
                .child(text("Create a PDF")),
        )
}
