#[cfg(target_os = "linux")]
#[path = "pdf/paginated.rs"]
mod paginated;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
#[path = "pdf/support.rs"]
mod support;

#[cfg(target_os = "linux")]
struct Quit(gtk::glib::MainLoop);

#[cfg(target_os = "linux")]
impl Drop for Quit {
    fn drop(&mut self) {
        let main_loop = self.0.clone();
        gtk::glib::idle_add_once(move || main_loop.quit());
    }
}

// why: an NSH app runs GTK and WebKit on the process's main thread, which a libtest test never is.
#[cfg(target_os = "linux")]
fn main() {
    if !std::env::args().any(|argument| argument == "--ignored") {
        println!("html_linux: ignored, it needs WebKitGTK and a display");
        return;
    }
    gtk::init().expect("a display");
    let context = gtk::glib::MainContext::default();
    let _owner = context.acquire().expect("the main thread's context");
    let main_loop = gtk::glib::MainLoop::new(Some(&context), false);
    let quit = Quit(main_loop.clone());
    let export = std::thread::spawn(move || {
        let _quit = quit;
        paginated::html_becomes_a_paginated_pdf();
    });
    main_loop.run();
    export.join().expect("the export passed");
    println!("html_linux: passed");
}

#[cfg(not(target_os = "linux"))]
fn main() {}
