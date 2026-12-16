#![cfg(target_os = "android")]

include!("main.rs");

use winit::platform::android::EventLoopBuilderExtAndroid;
use winit::platform::android::activity::AndroidApp;

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info));
    let client = app.external_data_path().map(|path| path.join("L2Killer"));
    if let Some(dir) = app.external_data_path() {
        install_crash_report(dir.join("killer_crash.txt"));
    }
    let event_loop = EventLoop::builder().with_android_app(app).build();
    run(Args { client, ..Args::default() }, event_loop);
}

/// Writes the panic message, where it happened and a backtrace to `path` (next to the
/// `L2Killer` folder), so a crash can be read by copying one file over USB, without adb.
fn install_crash_report(path: std::path::PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        let thread = std::thread::current().name().unwrap_or("?").to_owned();
        let report = format!("versão {}\nthread {thread}\n{info}\n\n{backtrace}\n", env!("CARGO_PKG_VERSION"));
        log::error!("{report}");
        let _ = std::fs::write(&path, report);
        previous(info);
    }));
}
