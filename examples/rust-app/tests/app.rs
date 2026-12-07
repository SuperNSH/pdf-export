use std::sync::OnceLock;
use std::time::SystemTime;

use nsh_core::prelude::*;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_pdf_export::{Capability, FakeBackend, PdfExport};
use nsh_testing::Headless;

static FAKE: OnceLock<FakeBackend> = OnceLock::new();

fn fake() -> FakeBackend {
    FAKE.get_or_init(|| FakeBackend::new(&Capability::ALL))
        .clone()
}

#[component]
pub fn TestApp() -> impl IntoElement {
    rust_app::screen(PdfExport::new(fake()))
}

#[test]
fn creates_a_pdf_with_the_fake_backend() -> Result<(), String> {
    let config = EngineConfig {
        clock: Clock::manual(SystemTime::UNIX_EPOCH),
        ..EngineConfig::new(Root::of::<TestApp>())
    };
    let mut app = Headless::start(config).map_err(|e| format!("the engine did not start: {e}"))?;
    app.wait_for("idle")?;
    app.press("id:create").map_err(|e| e.to_string())?;
    app.wait_for("created 8 bytes")?;
    Ok(())
}
