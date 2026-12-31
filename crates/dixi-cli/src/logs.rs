//! `dixi logs` tail and follow command.

use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::Duration;

use dixi_core::settings::LogLevel;

use crate::logging::tail_lines;

pub fn run_logs(path: &Path, level: LogLevel, lines: usize, follow: bool) -> i32 {
    let initial = match tail_lines(path, level, lines) {
        Ok(lines) => lines,
        Err(err) => {
            eprintln!("dixi logs: cannot read {}: {err}", path.display());
            return 1;
        }
    };
    for line in &initial {
        println!("{line}");
    }
    if !follow {
        return 0;
    }
    let mut printed = initial.len();
    loop {
        thread::sleep(Duration::from_millis(250));
        let Ok(next) = tail_lines(path, level, 10_000) else {
            continue;
        };
        if next.len() == printed {
            continue;
        }
        if next.len() > printed {
            for line in &next[printed..] {
                println!("{line}");
            }
            let _ = io::stdout().flush();
        } else {
            for line in &next {
                println!("{line}");
            }
        }
        printed = next.len();
    }
}
