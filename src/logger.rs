use std::collections::VecDeque;
use std::fs::{OpenOptions, remove_file, rename};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use chrono::Local;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub enum LogLevel {
    Info,
    Success,
    Warn,
    Error,
}

impl LogLevel {
    #[allow(dead_code)]
    pub fn badge(self) -> &'static str {
        match self {
            LogLevel::Info => "INFO",
            LogLevel::Success => "SUCCESS",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
        }
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: LogLevel,
    pub message: String,
}

static LOG_BUFFER: OnceLock<Mutex<VecDeque<LogEntry>>> = OnceLock::new();
static LOG_FILE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn get_buffer() -> &'static Mutex<VecDeque<LogEntry>> {
    LOG_BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(600)))
}

fn log_dir() -> PathBuf {
    let base = if let Some(appdata) = std::env::var_os("APPDATA") {
        PathBuf::from(appdata).join("SteamBooster")
    } else if let Some(home) = std::env::var_os("USERPROFILE") {
        PathBuf::from(home).join(".steambooster")
    } else {
        std::env::current_exe().unwrap_or_default().parent().unwrap_or_else(|| std::path::Path::new(".")).to_path_buf()
    };
    let dir = base.join("logs");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn log_file_path() -> PathBuf {
    log_dir().join("steambooster.log")
}

fn get_log_file() -> &'static Mutex<Option<PathBuf>> {
    LOG_FILE.get_or_init(|| Mutex::new(None))
}

fn ensure_log_file_initialized() {
    let mut guard = get_log_file().lock().unwrap();
    if guard.is_none() {
        *guard = Some(log_file_path());
    }
}

fn rotate_log_if_needed(path: &PathBuf) {
    let max_size = 5_000_000u64; // 5 MB
    let max_files = 3u32;

    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() < max_size {
            return;
        }
    } else {
        return;
    }

    // Rotate: steambooster.log.3 -> delete, .2 -> .3, .1 -> .2, .log -> .1
    for i in (1..max_files).rev() {
        let from = path.with_extension(format!("log.{}", i));
        let to = path.with_extension(format!("log.{}", i + 1));
        if from.exists() {
            if i + 1 == max_files {
                let _ = remove_file(&from);
            } else {
                let _ = rename(&from, &to);
            }
        }
    }
    let _ = rename(path, &path.with_extension("log.1"));
}

fn append_to_file(level: LogLevel, timestamp: &str, message: &str) {
    ensure_log_file_initialized();
    let path = match get_log_file().lock().unwrap().as_ref() {
        Some(p) => p.clone(),
        None => return,
    };

    rotate_log_if_needed(&path);

    let level_str = match level {
        LogLevel::Info => "INFO",
        LogLevel::Success => "SUCC",
        LogLevel::Warn => "WARN",
        LogLevel::Error => "ERROR",
    };

    let line = format!("[{}] [{}] {}\n", timestamp, level_str, message);

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(line.as_bytes());
    }
}

pub fn log(level: LogLevel, message: &str) {
    let now = Local::now();
    let time_str = now.format("%H:%M:%S").to_string();
    let entry = LogEntry {
        timestamp: time_str.clone(),
        level,
        message: message.to_string(),
    };
    let mut buf = get_buffer().lock().unwrap();
    if buf.len() >= 500 {
        buf.pop_front();
    }
    buf.push_back(entry);

    // Also write to file
    append_to_file(level, &time_str, message);
}

pub fn log_info(message: &str) {
    log(LogLevel::Info, message);
}

pub fn log_success(message: &str) {
    log(LogLevel::Success, message);
}

pub fn log_warn(message: &str) {
    log(LogLevel::Warn, message);
}

pub fn log_error(message: &str) {
    log(LogLevel::Error, message);
}

pub fn get_logs() -> Vec<LogEntry> {
    let buf = get_buffer().lock().unwrap();
    buf.iter().cloned().collect()
}

pub fn clear_logs() {
    let mut buf = get_buffer().lock().unwrap();
    buf.clear();
}

/// Canlı logları CSV olarak dışa aktarır
pub fn export_logs_csv(path: &std::path::Path) -> Result<(), String> {
    let logs = get_logs();
    if logs.is_empty() {
        return Err("Dışa aktarılacak log kaydı bulunamadı.".to_string());
    }
    let mut csv = String::from("timestamp,level,message\n");
    for entry in &logs {
        csv.push_str(&format!(
            "{},{},{}\n",
            entry.timestamp,
            entry.level.badge(),
            entry.message.replace('"', "\"\"")
        ));
    }
    std::fs::write(path, csv)
        .map(|_| ())
        .map_err(|e| format!("Log CSV dışa aktarma hatası: {}", e))
}

/// Canlı logları metin dosyası olarak dışa aktarır
pub fn export_logs_txt(path: &std::path::Path) -> Result<(), String> {
    let logs = get_logs();
    if logs.is_empty() {
        return Err("Dışa aktarılacak log kaydı bulunamadı.".to_string());
    }
    let mut text = String::new();
    for entry in &logs {
        text.push_str(&format!("[{}] [{}] {}\n", entry.timestamp, entry.level.badge(), entry.message));
    }
    std::fs::write(path, text)
        .map(|_| ())
        .map_err(|e| format!("Log TXT dışa aktarma hatası: {}", e))
}
