#![cfg(target_os = "android")]

include!("main.rs");

use winit::platform::android::EventLoopBuilderExtAndroid;
use winit::platform::android::activity::AndroidApp;

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let dir = app.external_data_path();
    // The app folder may not exist yet right after install; Downloads is the copy that is
    // easy to reach from the phone's own file manager.
    if let Some(dir) = &dir {
        let _ = std::fs::create_dir_all(dir);
        lobby::config::set_base_dir(dir.clone());
    }
    let reports: Vec<std::path::PathBuf> =
        dir.iter().cloned().chain([std::path::PathBuf::from("/storage/emulated/0/Download")]).collect();
    install_diary(reports.iter().map(|d| d.join("killer_log.txt")).collect());
    install_crash_report(reports.iter().map(|d| d.join("killer_crash.txt")).collect());
    log::info!("android_main: início, versão {}", env!("CARGO_PKG_VERSION"));
    log::info!("pastas: externa={dir:?} interna={:?}", app.internal_data_path());
    let client = dir.map(|path| path.join("L2Killer"));
    log::info!("cliente: {client:?} existe={}", client.as_ref().is_some_and(|c| c.is_dir()));
    platform::set_android_app(app.clone());
    let event_loop = EventLoop::builder().with_android_app(app).build();
    log::info!("event loop: {}", if event_loop.is_ok() { "ok" } else { "falhou" });
    run(Args { client, ..Args::default() }, event_loop);
    log::info!("run terminou");
    // NativeActivity stays on screen (black) after android_main returns; leave for real.
    std::process::exit(0);
}

/// Logs to logcat and, line by line with a flush each time, to `path`, so the last line
/// written shows how far the app got before a native crash that no panic hook can see.
struct Diary {
    android: android_logger::AndroidLogger,
    files: std::sync::Mutex<Vec<std::fs::File>>,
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
        if let Ok(mut files) = self.files.lock() {
            use std::io::Write as _;
            let line = format!(
                "{:>8.3}s {:<5} {}: {}\n",
                self.start.elapsed().as_secs_f32(),
                record.level(),
                record.target(),
                record.args()
            );
            for file in files.iter_mut() {
                let _ = file.write_all(line.as_bytes());
                let _ = file.flush();
                let _ = file.sync_data();
            }
        }
    }

    fn flush(&self) {}
}

fn install_diary(paths: Vec<std::path::PathBuf>) {
    let files = paths.iter().filter_map(|path| std::fs::File::create(path).ok()).collect();
    let android = android_logger::AndroidLogger::new(android_logger::Config::default().with_max_level(log::LevelFilter::Info));
    let diary = Diary { android, files: std::sync::Mutex::new(files), start: std::time::Instant::now() };
    if log::set_boxed_logger(Box::new(diary)).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

/// Writes the panic message, where it happened and a backtrace to `path` (next to the
/// `L2Killer` folder), so a crash can be read by copying one file over USB, without adb.
fn install_crash_report(paths: Vec<std::path::PathBuf>) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        let thread = std::thread::current().name().unwrap_or("?").to_owned();
        let report = format!("versão {}\nthread {thread}\n{info}\n\n{backtrace}\n", env!("CARGO_PKG_VERSION"));
        log::error!("{report}");
        for path in &paths {
            let _ = std::fs::write(path, &report);
        }
        previous(info);
    }));
}
