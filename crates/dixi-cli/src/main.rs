use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use dixi_app::NativeLaunchOptions;
use dixi_cli::bench_cmd::{benchmark, render_bench};
use dixi_cli::cameras::render_cameras;
use dixi_cli::doctor::{doctor, render as render_doctor};
use dixi_cli::logging::{LogOptions, init_logging};
use dixi_cli::logs::run_logs;
use dixi_cli::models_cmd::{render as render_models, report_from_error, report_from_manifest};
use dixi_cli::paths::resolve_config_root;
use dixi_cli::replay_cmd::{render_replay, replay_bundle};
use dixi_core::settings::{LogFormat, LogLevel, Settings};
use dixi_core::store::Store;
use dixi_vision::{CameraBackend, ModelId, NokhwaBackend, verify_embedded_models, verify_manifest};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CliLogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl From<CliLogLevel> for LogLevel {
    fn from(value: CliLogLevel) -> Self {
        match value {
            CliLogLevel::Error => LogLevel::Error,
            CliLogLevel::Warn => LogLevel::Warn,
            CliLogLevel::Info => LogLevel::Info,
            CliLogLevel::Debug => LogLevel::Debug,
            CliLogLevel::Trace => LogLevel::Trace,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CliLogFormat {
    Text,
    Json,
}

impl From<CliLogFormat> for LogFormat {
    fn from(value: CliLogFormat) -> Self {
        match value {
            CliLogFormat::Text => LogFormat::Text,
            CliLogFormat::Json => LogFormat::Json,
        }
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "dixi",
    version,
    about = "Touchless projection canvas",
    subcommand_precedence_over_arg = true
)]
struct Cli {
    #[arg(long, global = true, value_name = "DIR")]
    config: Option<PathBuf>,
    #[arg(long, global = true)]
    json: bool,
    #[arg(long, global = true, value_enum, value_name = "LEVEL")]
    log_level: Option<CliLogLevel>,
    #[arg(long, global = true, value_enum, value_name = "FORMAT")]
    log_format: Option<CliLogFormat>,
    #[arg(long, global = true, value_name = "PATH")]
    log_file: Option<PathBuf>,
    #[arg(long, global = true, value_parser = clap::value_parser!(u32).range(1..=120))]
    fps_cap: Option<u32>,
    #[command(subcommand)]
    command: Option<CliCommand>,
}

#[derive(Subcommand, Debug)]
enum CliCommand {
    /// Launch the native control and projection windows
    Run {
        #[arg(long, value_name = "ID")]
        camera: Option<String>,
        #[arg(long, value_name = "ID")]
        monitor: Option<String>,
        #[arg(long, value_name = "BUNDLE")]
        replay: Option<PathBuf>,
        #[arg(long, value_name = "BUNDLE")]
        record: Option<PathBuf>,
    },
    /// List available cameras
    Cameras,
    /// List available displays
    Monitors,
    /// Start the calibration wizard
    Calibrate {
        #[arg(long, value_name = "ID")]
        camera: Option<String>,
    },
    /// Replay a recorded landmark or frame bundle
    Replay {
        #[arg(value_name = "BUNDLE")]
        bundle: PathBuf,
        #[arg(long, default_value = "draw", value_parser = ["draw", "shapes"])]
        scene: String,
    },
    /// Benchmark a bundle against release gates
    Bench {
        #[arg(
            value_name = "BUNDLE",
            required_unless_present = "replay",
            conflicts_with = "replay"
        )]
        bundle: Option<PathBuf>,
        /// Bundle path (alias for the positional argument)
        #[arg(long, value_name = "BUNDLE")]
        replay: Option<PathBuf>,
        /// Record numbers with failing gates reported without a nonzero exit
        #[arg(long)]
        smoke: bool,
    },
    /// Check toolchain, config, devices, models, and Rune pin
    Doctor,
    /// Tail the log file or follow new entries
    Logs {
        #[arg(long, default_value_t = 50)]
        lines: usize,
        #[arg(long)]
        follow: bool,
        #[arg(long, value_enum)]
        level: Option<CliLogLevel>,
    },
    /// Model verification commands
    Models {
        #[command(subcommand)]
        command: ModelsCommand,
    },
}

#[derive(Subcommand, Debug)]
enum ModelsCommand {
    /// Verify embedded model hashes against the manifest
    Verify {
        /// Verify a manifest file instead of the embedded manifest
        #[arg(long, value_name = "FILE")]
        manifest: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if raw_args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--snap" | "--tree" | "--html" | "--script" | "--list-windows"
        )
    }) {
        let options = NativeLaunchOptions {
            settings: Settings::default(),
            config_root: resolve_config_root(None),
            camera_id: None,
            monitor_id: None,
            replay: None,
            record: None,
            start_calibration: false,
        };
        #[cfg(feature = "devtools")]
        {
            return match dixi_app::launch_native(options) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("dixi: {err}");
                    ExitCode::FAILURE
                }
            };
        }
        #[cfg(not(feature = "devtools"))]
        {
            let _ = options;
            eprintln!("dixi: snapshot flags require a build with the devtools feature");
            return ExitCode::from(2);
        }
    }
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            let code = if err.use_stderr() { 2 } else { 0 };
            let _ = err.print();
            return ExitCode::from(code);
        }
    };
    let root = resolve_config_root(cli.config.as_deref());
    let store = Store::new(&root);
    let load = store.load_settings();
    let warning = load.warning().map(str::to_owned);
    let mut settings = load.into_settings();
    if let Some(cap) = cli.fps_cap {
        settings.fps_cap = cap;
    }
    if let Some(level) = cli.log_level {
        settings.log_level = level.into();
    }
    if let Some(format) = cli.log_format {
        settings.log_format = format.into();
    }
    if let Some(file) = cli.log_file.clone() {
        settings.log_file = Some(file);
    }
    if let Err(err) = settings.validate() {
        eprintln!("dixi: invalid settings: {err}");
        return ExitCode::from(2);
    }
    let log_file = settings
        .log_file
        .clone()
        .unwrap_or_else(|| root.join("dixi.log"));
    if !matches!(cli.command, Some(CliCommand::Logs { .. })) {
        let _handle = init_logging(&LogOptions {
            level: settings.log_level,
            format: settings.log_format,
            file: log_file.clone(),
        });
        tracing::info!("dixi command starting");
        if let Some(warning) = warning {
            tracing::warn!("{warning}");
        }
    }
    let json = cli.json;
    let result = dispatch(cli, &root, settings, log_file, json);
    match result {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("dixi: {err}");
            ExitCode::FAILURE
        }
    }
}

fn dispatch(
    cli: Cli,
    root: &std::path::Path,
    settings: Settings,
    log_file: PathBuf,
    json: bool,
) -> Result<u8, String> {
    match cli.command.unwrap_or(CliCommand::Run {
        camera: None,
        monitor: None,
        replay: None,
        record: None,
    }) {
        CliCommand::Run {
            camera,
            monitor,
            replay,
            record,
        } => {
            if let Some(ref bundle) = replay
                && record.is_none()
            {
                let summary = replay_bundle(bundle, "draw", &settings)?;
                println!("{}", render_replay(&summary, json));
                return Ok(0);
            }
            dixi_app::launch_native(NativeLaunchOptions {
                settings,
                config_root: root.to_path_buf(),
                camera_id: camera,
                monitor_id: monitor,
                replay,
                record,
                start_calibration: false,
            })?;
            Ok(0)
        }
        CliCommand::Cameras => {
            let cameras = NokhwaBackend.list().unwrap_or_default();
            let output = render_cameras(&cameras, json).map_err(|err| err.to_string())?;
            if json || !output.is_empty() {
                println!("{output}");
            }
            Ok(0)
        }
        CliCommand::Monitors => {
            let monitors = dixi_app::platform_monitors();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&monitors).map_err(|err| err.to_string())?
                );
            } else {
                for monitor in monitors {
                    println!("{}\t{}", monitor.index, monitor.name);
                }
            }
            Ok(0)
        }
        CliCommand::Calibrate { camera } => {
            let cameras = NokhwaBackend.list().unwrap_or_default();
            if cameras.is_empty() {
                return Err("no camera available for calibration".into());
            }
            dixi_app::launch_native(NativeLaunchOptions {
                settings,
                config_root: root.to_path_buf(),
                camera_id: camera,
                monitor_id: None,
                replay: None,
                record: None,
                start_calibration: true,
            })?;
            Ok(0)
        }
        CliCommand::Replay { bundle, scene } => {
            let summary = replay_bundle(&bundle, &scene, &settings)?;
            println!("{}", render_replay(&summary, json));
            Ok(0)
        }
        CliCommand::Bench {
            bundle,
            replay,
            smoke,
        } => {
            let path = replay
                .or(bundle)
                .ok_or_else(|| "bench requires a bundle path".to_string())?;
            let report = benchmark(&path, &settings)?;
            println!("{}", render_bench(&report, json));
            Ok(if report.passed || smoke { 0 } else { 1 })
        }
        CliCommand::Doctor => {
            let report = doctor(root, &settings);
            println!("{}", render_doctor(&report, json));
            Ok(if report.ok { 0 } else { 1 })
        }
        CliCommand::Logs {
            lines,
            follow,
            level,
        } => {
            let effective = level.map_or(settings.log_level, LogLevel::from);
            Ok(u8::try_from(run_logs(&log_file, effective, lines, follow)).unwrap_or(1))
        }
        CliCommand::Models { command } => match command {
            ModelsCommand::Verify { manifest } => {
                let verified = match manifest {
                    Some(path) => std::fs::read_to_string(&path)
                        .map_err(|err| format!("{}: {err}", path.display()))
                        .and_then(|json| {
                            verify_manifest(&json, |file| {
                                ModelId::from_file(file).map(ModelId::bytes)
                            })
                            .map_err(|err| err.to_string())
                        }),
                    None => verify_embedded_models().map_err(|err| err.to_string()),
                };
                match verified {
                    Ok(manifest) => {
                        println!("{}", render_models(&report_from_manifest(&manifest), json));
                        Ok(0)
                    }
                    Err(err) => {
                        let report = report_from_error(&err);
                        println!("{}", render_models(&report, json));
                        Ok(1)
                    }
                }
            }
        },
    }
}
