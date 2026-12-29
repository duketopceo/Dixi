use std::process::ExitCode;

const USAGE: &str = "\
dixi - touchless projection canvas

USAGE:
    dixi [OPTIONS]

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
