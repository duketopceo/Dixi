use std::process::ExitCode;

use dixi_cli::cameras::run_cameras;
use dixi_vision::NokhwaBackend;

const USAGE: &str = "\
dixi - touchless projection canvas

USAGE:
    dixi [OPTIONS]
    dixi cameras [--json]

OPTIONS:
    -V, --version    Print the version
    -h, --help       Print this help
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("-V" | "--version") => {
            println!("dixi {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("-h" | "--help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("cameras") => run_cameras_command(&args[1..]),
        None => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
        Some(other) => {
            eprintln!("dixi: unknown argument `{other}`");
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run_cameras_command(args: &[String]) -> ExitCode {
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            other => {
                eprintln!("dixi cameras: unknown argument `{other}`");
                eprint!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    match run_cameras(&NokhwaBackend, json) {
        Ok(output) => {
            if !output.is_empty() {
                println!("{output}");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("dixi cameras: {err}");
            ExitCode::FAILURE
        }
    }
}
