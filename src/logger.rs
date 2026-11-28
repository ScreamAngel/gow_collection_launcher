use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static LOG_FILE: OnceLock<Mutex<File>> = OnceLock::new();
static CRASH_FILE: OnceLock<PathBuf> = OnceLock::new();

pub fn init_logging(base_dir: &Path) {
    // Force backtrace on
    unsafe {
        std::env::set_var("RUST_BACKTRACE", "1");
    }

    let log_path = base_dir.join("gow_hub.log");
    let crash_path = base_dir.join("gow_crash.log");
    let _ = CRASH_FILE.set(crash_path.clone());

    if let Ok(file) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = LOG_FILE.set(Mutex::new(file));
    }

    log_msg(
        "INFO",
        &format!(
            "=== God of War Hub Başlatıldı (PID: {}) [Dizin: {}] ===",
            std::process::id(),
            base_dir.display()
        ),
    );

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let backtrace = std::backtrace::Backtrace::capture();
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string();

        let mut crash_text = String::new();
        crash_text.push_str("\n=======================================================\n");
        crash_text.push_str(&format!("[{}] FATAL APPLICATION CRASH / PANIC\n", now));
        crash_text.push_str(&format!("Hata Mesajı: {}\n", panic_info));
        if let Some(loc) = panic_info.location() {
            crash_text.push_str(&format!("Konum: {}:{}:{}\n", loc.file(), loc.line(), loc.column()));
        }
        crash_text.push_str(&format!("\nStack Backtrace:\n{}\n", backtrace));
        crash_text.push_str("=======================================================\n\n");

        eprintln!("{}", crash_text);

        if let Some(mutex) = LOG_FILE.get() {
            if let Ok(mut f) = mutex.lock() {
                let _ = f.write_all(crash_text.as_bytes());
                let _ = f.flush();
            }
        }

        if let Some(crash_p) = CRASH_FILE.get() {
            let _ = std::fs::write(crash_p, &crash_text);
        }

        default_hook(panic_info);
    }));
}

pub fn log_msg(level: &str, msg: &str) {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string();
    let formatted = format!("[{}] [{}] {}\n", now, level, msg);
    eprint!("{}", formatted);
    if let Some(mutex) = LOG_FILE.get() {
        if let Ok(mut f) = mutex.lock() {
            let _ = f.write_all(formatted.as_bytes());
            let _ = f.flush();
        }
    }
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {
        $crate::logger::log_msg("INFO", &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => {
        $crate::logger::log_msg("WARN", &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => {
        $crate::logger::log_msg("ERROR", &format!($($arg)*))
    };
}
