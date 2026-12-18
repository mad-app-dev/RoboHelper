//! A small log file, two generations of it. Neither keys nor texts are ever logged.

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const LIMIT: u64 = 512 * 1024;

struct Output {
    file: Option<File>,
    path: PathBuf,
    written: u64,
}

struct Logger(Mutex<Output>);

fn open(path: &Path) -> (Option<File>, u64) {
    let file = OpenOptions::new().create(true).append(true).open(path).ok();
    let written = file
        .as_ref()
        .and_then(|file| file.metadata().ok())
        .map_or(0, |metadata| metadata.len());
    (file, written)
}

/// Seconds since the epoch as "2026-01-31 23:59:59" UTC.
fn timestamp(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Days to a calendar date, counting years from March so that leap days come last.
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_shifted + 2) / 5 + 1;
    let month = if month_shifted < 10 {
        month_shifted + 3
    } else {
        month_shifted - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        let ours = metadata.target().starts_with("robo") || metadata.target().starts_with("ai_");
        metadata.level()
            <= if ours {
                log::Level::Info
            } else {
                log::Level::Warn
            }
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let line = format!(
            "{} {} {}: {}\n",
            timestamp(now),
            record.level(),
            record.target(),
            record.args()
        );
        if cfg!(debug_assertions) {
            eprint!("{line}");
        }
        let Ok(mut output) = self.0.lock() else {
            return;
        };
        if output.written > LIMIT {
            output.file = None;
            let _ = std::fs::rename(&output.path, output.path.with_extension("1.log"));
            (output.file, output.written) = open(&output.path);
        }
        if let Some(file) = output.file.as_mut() {
            if file.write_all(line.as_bytes()).is_ok() {
                output.written += line.len() as u64;
            }
        }
    }

    fn flush(&self) {}
}

pub fn start(directory: &Path) {
    let _ = std::fs::create_dir_all(directory);
    let path = directory.join("robohelper.log");
    let (file, written) = open(&path);
    let logger = Logger(Mutex::new(Output {
        file,
        path,
        written,
    }));
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_dates_from_the_epoch() {
        assert_eq!(timestamp(0), "1970-01-01 00:00:00");
        assert_eq!(timestamp(951_827_696), "2000-02-29 12:34:56");
        assert_eq!(timestamp(1_798_761_599), "2026-12-31 23:59:59");
    }
}
