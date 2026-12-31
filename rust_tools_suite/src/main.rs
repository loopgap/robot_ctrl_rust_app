// Keep a console when CLI support is compiled, otherwise Windows hides the
// status/error text emitted by `enter-bootloader` and the other commands.
#![cfg_attr(
    all(target_os = "windows", not(feature = "cli")),
    windows_subsystem = "windows"
)]

#[cfg(not(any(feature = "gui", feature = "cli")))]
compile_error!(
    "rust_tools_suite requires at least one interface feature: \
     enable `gui` and/or `cli` (e.g. --features gui)."
);

#[cfg(feature = "gui")]
mod app;
#[cfg(any(feature = "gui", feature = "cli"))]
mod at32_boot_entry;
#[cfg(feature = "cli")]
mod cli;
mod error;
#[cfg(feature = "gui")]
mod file_ops;
#[cfg(feature = "gui")]
mod guide;
#[cfg(feature = "gui")]
mod i18n;
#[cfg(feature = "gui")]
mod icons;
#[cfg(feature = "gui")]
mod settings;
#[cfg(feature = "gui")]
mod theme;
#[cfg(feature = "gui")]
mod tools;
#[cfg(feature = "gui")]
mod workflow;

#[cfg(feature = "gui")]
use app::ToolSuiteApp;
#[cfg(feature = "gui")]
use eframe::egui;
#[cfg(feature = "gui")]
use theme::{apply_theme, install_font_fallback};

#[cfg(feature = "cli")]
use clap::Parser;
#[cfg(feature = "cli")]
use colored::Colorize;
#[cfg(feature = "cli")]
use std::io::IsTerminal;
use std::process::ExitCode;

#[cfg(feature = "cli")]
#[derive(Parser, Debug)]
#[command(name = "rust_tools_suite")]
#[command(about = "Rust Tools Suite", long_about = None)]
struct Args {
    #[arg(long, short = 'g')]
    gui: bool,
    /// Open the full editor directly.
    #[cfg(all(windows, feature = "gpui"))]
    #[arg(long)]
    classic: bool,
    #[arg(short, long)]
    port: Option<String>,
    #[arg(short, long, value_parser = clap::value_parser!(u32).range(1..))]
    baud: Option<u32>,
    #[arg(long)]
    doctor: bool,
    #[command(subcommand)]
    command: Option<cli::Commands>,
}

#[cfg(feature = "cli")]
impl Args {
    fn into_command(self) -> Option<cli::Commands> {
        if self.gui {
            None
        } else if self.command.is_some() {
            self.command
        } else if self.doctor {
            Some(cli::Commands::Doctor)
        } else if self.port.is_some() || self.baud.is_some() {
            Some(cli::Commands::Connect {
                port: self.port,
                baud: self.baud,
            })
        } else {
            None
        }
    }
}

#[cfg(all(test, feature = "cli"))]
#[test]
fn doctor_flag_and_subcommand_select_cli() {
    for arg in ["--doctor", "doctor"] {
        assert!(matches!(
            Args::try_parse_from(["rust_tools_suite", arg])
                .unwrap()
                .into_command(),
            Some(cli::Commands::Doctor)
        ));
    }
    assert!(
        Args::try_parse_from(["rust_tools_suite", "--gui", "--doctor"])
            .unwrap()
            .into_command()
            .is_none()
    );
}

#[cfg(all(test, feature = "cli"))]
#[test]
fn non_interactive_connections_require_port_and_baud() {
    for args in [
        vec!["connect"],
        vec!["connect", "--port", "unused"],
        vec!["connect", "--baud", "115200"],
        vec!["--port", "unused"],
        vec!["--baud", "115200"],
    ] {
        let command = Args::try_parse_from(std::iter::once("rust_tools_suite").chain(args))
            .unwrap()
            .into_command()
            .unwrap();
        let error = cli::run_cli(command, false).unwrap_err();
        assert!(error.contains("--port") && error.contains("--baud"));
    }
}

#[cfg(all(test, feature = "cli"))]
#[test]
fn serial_commands_reject_zero_baud_before_opening_a_port() {
    for command in ["", "connect", "enter-bootloader"] {
        let mut args = vec!["rust_tools_suite"];
        if !command.is_empty() {
            args.push(command);
        }
        if command == "enter-bootloader" {
            args.extend(["--boot-key-file", "unused"]);
        }
        args.extend(["--port", "unused", "--baud", "0"]);
        assert_eq!(
            Args::try_parse_from(&args).unwrap_err().kind(),
            clap::error::ErrorKind::ValueValidation
        );
        *args.last_mut().unwrap() = "115200";
        assert!(Args::try_parse_from(args).unwrap().into_command().is_some());
    }
}

#[cfg(target_os = "linux")]
fn check_linux_env() {
    if std::env::var("WINIT_UNIX_BACKEND").is_err() {
        std::env::set_var("WINIT_UNIX_BACKEND", "wayland,x11");
    }
}

fn main() -> ExitCode {
    #[cfg(target_os = "linux")]
    check_linux_env();

    #[cfg(feature = "cli")]
    let args = Args::parse();
    #[cfg(all(windows, feature = "gpui", feature = "cli"))]
    let classic = args.classic;
    #[cfg(feature = "cli")]
    if let Some(command) = args.into_command() {
        if let Err(error) = cli::run_cli(command, std::io::stdin().is_terminal()) {
            eprintln!("{}", error.red());
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }

    #[cfg(feature = "gui")]
    {
        let app = ToolSuiteApp::default();
        #[cfg(all(windows, feature = "gpui", not(feature = "cli")))]
        let classic = std::env::args_os().skip(1).any(|arg| arg == "--classic");
        #[cfg(all(windows, feature = "gpui"))]
        let app = if classic {
            app
        } else if let Some(app) = app::desktop::run(app) {
            app
        } else {
            return ExitCode::SUCCESS;
        };
        if let Err(error) = run_gui(app) {
            eprintln!("Rust Tools Suite: {error}");
            return ExitCode::FAILURE;
        }
        ExitCode::SUCCESS
    }

    #[cfg(not(feature = "gui"))]
    {
        eprintln!("GUI feature not enabled. Use --gui with the 'gui' feature, or enable it in Cargo.toml.");
        ExitCode::FAILURE
    }
}

#[cfg(feature = "gui")]
fn run_gui(app: ToolSuiteApp) -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1320.0, 860.0])
        .with_min_inner_size([980.0, 640.0])
        .with_title("Rust Tools Suite");

    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!(
        "../../assets/branding/rust_tools_suite_app_256.png"
    )) {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Rust Tools Suite",
        options,
        Box::new(move |cc| {
            install_font_fallback(&cc.egui_ctx);
            apply_theme(&cc.egui_ctx, true);
            Ok(Box::new(app))
        }),
    )
}
