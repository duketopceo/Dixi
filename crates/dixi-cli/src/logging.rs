//! Tracing subscriber layer with an in-memory ring and rotating log file.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use dixi_core::logbuf::{LogEntry, LogRing, allows_level};
use dixi_core::settings::{LogFormat, LogLevel};
use serde_json::json;
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::registry;
use tracing_subscriber::util::SubscriberInitExt;

/// Maximum log file size before rotation.
pub const MAX_LOG_BYTES: u64 = 1_048_576;

/// Effective logging configuration.
#[derive(Debug, Clone)]
pub struct LogOptions {
    pub level: LogLevel,
    pub format: LogFormat,
    pub file: PathBuf,
}

/// Shared in-memory log ring for the running process.
#[derive(Debug, Clone)]
pub struct LogHandle {
    ring: Arc<Mutex<LogRing>>,
}

impl LogHandle {
    pub fn ring(&self) -> &Arc<Mutex<LogRing>> {
        &self.ring
    }
}

#[derive(Default)]
struct FieldVisitor {
    message: Option<String>,
    fields: Vec<(String, String)>,
}

impl Visit for FieldVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        let rendered = format!("{value:?}");
        if field.name() == "message" {
            self.message = Some(rendered);
        } else {
            self.fields.push((field.name().to_owned(), rendered));
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = Some(value.to_owned());
        } else {
            self.fields
                .push((field.name().to_owned(), value.to_owned()));
        }
    }
}

struct Sink {
    format: LogFormat,
    file: Option<File>,
    file_path: PathBuf,
}

impl Sink {
    fn open(format: LogFormat, path: &Path) -> Self {
        let file = open_rotating(path).ok();
        Self {
            format,
            file,
            file_path: path.to_path_buf(),
        }
    }

    fn emit(
        &mut self,
        level: LogLevel,
        timestamp_ms: u64,
        target: &str,
        message: &str,
        fields: &[(String, String)],
    ) {
        let line = match self.format {
            LogFormat::Text => {
                let extra = fields
                    .iter()
                    .map(|(name, value)| format!(" {name}={value}"))
                    .collect::<String>();
                format!(
                    "{} {:<5} {}: {}{extra}",
                    timestamp_ms,
                    level.as_str(),
                    target,
                    message
                )
            }
            LogFormat::Json => {
                let mut object = serde_json::Map::new();
                object.insert("timestamp".into(), json!(timestamp_ms));
                object.insert("timestamp_ms".into(), json!(timestamp_ms));
                object.insert("level".into(), json!(level.as_str()));
                object.insert("target".into(), json!(target));
                object.insert("message".into(), json!(message));
                for (name, value) in fields {
                    object.insert(name.clone(), json!(value));
                }
                serde_json::Value::Object(object).to_string()
            }
        };
        let _ = writeln!(io::stderr(), "{line}");
        if self.file.is_none() {
            self.file = open_rotating(&self.file_path).ok();
        }
        if let Some(file) = self.file.as_mut() {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    }
}

fn open_rotating(path: &Path) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Ok(metadata) = fs::metadata(path) {
        if metadata.len() >= MAX_LOG_BYTES {
            let rotated = PathBuf::from(format!("{}.1", path.display()));
            fs::rename(path, rotated)?;
        }
    }
    OpenOptions::new().create(true).append(true).open(path)
}

struct AppLayer {
    ring: Arc<Mutex<LogRing>>,
    sink: Arc<Mutex<Sink>>,
    started: Instant,
    minimum: LogLevel,
}

impl<S> Layer<S> for AppLayer
where
    S: Subscriber,
{
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let level = match *event.metadata().level() {
            tracing::Level::ERROR => LogLevel::Error,
            tracing::Level::WARN => LogLevel::Warn,
            tracing::Level::INFO => LogLevel::Info,
            tracing::Level::DEBUG => LogLevel::Debug,
            tracing::Level::TRACE => LogLevel::Trace,
        };
        if !allows_level(level, self.minimum) {
            return;
        }
        let mut visitor = FieldVisitor::default();
        event.record(&mut visitor);
        let message = visitor.message.unwrap_or_default();
        let timestamp_ms = self.started.elapsed().as_millis() as u64;
        let target = event.metadata().target();
        if let Ok(mut ring) = self.ring.lock() {
            ring.push(LogEntry {
                timestamp_ms,
                level,
                target: target.to_owned(),
                message: message.clone(),
            });
        }
        if let Ok(mut sink) = self.sink.lock() {
            sink.emit(level, timestamp_ms, target, &message, &visitor.fields);
        }
    }
}

/// Installs the process-wide tracing subscriber. Calling again is harmless.
pub fn init_logging(options: &LogOptions) -> LogHandle {
    let ring = Arc::new(Mutex::new(LogRing::new()));
    let sink = Arc::new(Mutex::new(Sink::open(options.format, &options.file)));
    let layer = AppLayer {
        ring: Arc::clone(&ring),
        sink,
        started: Instant::now(),
        minimum: options.level,
    };
    let filter = tracing_subscriber::filter::LevelFilter::from_level(tracing_level(options.level));
    if let Err(err) = registry().with(filter).with(layer).try_init() {
        eprintln!("dixi: logging subscriber was not installed: {err}");
    }
    LogHandle { ring }
}

fn tracing_level(level: LogLevel) -> tracing::Level {
    match level {
        LogLevel::Error => tracing::Level::ERROR,
        LogLevel::Warn => tracing::Level::WARN,
        LogLevel::Info => tracing::Level::INFO,
        LogLevel::Debug => tracing::Level::DEBUG,
        LogLevel::Trace => tracing::Level::TRACE,
    }
}

/// Reads up to `lines` newest matching lines from a log file.
pub fn tail_lines(path: &Path, level: LogLevel, lines: usize) -> io::Result<Vec<String>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let all: Vec<String> = text
        .lines()
        .filter(|line| line_matches_level(line, level))
        .map(str::to_owned)
        .collect();
    let start = all.len().saturating_sub(lines);
    Ok(all[start..].to_vec())
}

fn line_matches_level(line: &str, level: LogLevel) -> bool {
    let lower = line.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix('{') {
        let value = rest.trim_start();
        if let Some(at) = value.find("\"level\":\"") {
            let after = &value[at + 9..];
            if let Some(end) = after.find('"') {
                let parsed = &after[..end];
                let highest = order_for_text(parsed);
                return order_for_text(level.as_str()) <= highest;
            }
        }
        return true;
    }
    for candidate in ["error", "warn", "info", "debug", "trace"] {
        if lower.split_whitespace().any(|token| token == candidate) {
            return order_for_text(level.as_str()) <= order_for_text(candidate);
        }
    }
    true
}

fn order_for_text(text: &str) -> u8 {
    match text {
        "error" => 0,
        "warn" => 1,
        "info" => 2,
        "debug" => 3,
        "trace" => 4,
        _ => 5,
    }
}
