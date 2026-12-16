#![cfg(target_os = "android")]

include!("main.rs");

use winit::platform::android::EventLoopBuilderExtAndroid;
use winit::platform::android::activity::AndroidApp;

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let dir = app.external_data_path();
    if let Some(dir) = &dir {
        install_diary(dir.join("killer_log.txt"));
        install_crash_report(dir.join("killer_crash.txt"));
    } else {
        android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info));
    }
    log::info!("android_main: início, versão {}", env!("CARGO_PKG_VERSION"));
    let client = dir.map(|path| path.join("L2Killer"));
    log::info!("cliente: {client:?} existe={}", client.as_ref().is_some_and(|c| c.is_dir()));
    let event_loop = EventLoop::builder().with_android_app(app).build();
    log::info!("event loop: {}", if event_loop.is_ok() { "ok" } else { "falhou" });
    run(Args { client, ..Args::default() }, event_loop);
    log::info!("run terminou");
}

/// Logs to logcat and, line by line with a flush each time, to `path`, so the last line
/// written shows how far the app got before a native crash that no panic hook can see.
struct Diary {
    android: android_logger::AndroidLogger,
    file: std::sync::Mutex<Option<std::fs::File>>,
    start: std::time::Instant,
}

impl log::Log for Diary {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        self.android.log(record);
        if let Ok(mut file) = self.file.lock()
            && let Some(file) = file.as_mut()
        {
            use std::io::Write as _;
            let _ = writeln!(
                file,
                "{:>8.3}s {:<5} {}: {}",
                self.start.elapsed().as_secs_f32(),
                record.level(),
                record.target(),
                record.args()
            );
            let _ = file.flush();
            let _ = file.sync_data();
        }
    }

    fn flush(&self) {}
}

fn install_diary(path: std::path::PathBuf) {
    let file = std::fs::File::create(&path).ok();
    let android = android_logger::AndroidLogger::new(android_logger::Config::default().with_max_level(log::LevelFilter::Info));
    let diary = Diary { android, file: std::sync::Mutex::new(file), start: std::time::Instant::now() };
    if log::set_boxed_logger(Box::new(diary)).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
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
