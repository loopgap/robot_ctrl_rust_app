use crate::at32_boot_entry::{enter_bootloader, load_key_file};
use clap::Subcommand;
use colored::*;
use inquire::Select;
use serialport::available_ports;
use std::path::PathBuf;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Authenticate the running AT32 application and request a Bootloader reset.
    EnterBootloader {
        #[arg(short, long)]
        port: String,
        #[arg(short, long, default_value_t = 115200)]
        #[arg(value_parser = clap::value_parser!(u32).range(1..))]
        baud: u32,
        /// 32-byte product key file. It is read only for this invocation.
        #[arg(long)]
        boot_key_file: PathBuf,
        /// Optional client nonce in hexadecimal; random by default.
        #[arg(long)]
        nonce: Option<String>,
    },
    Connect {
        #[arg(short, long)]
        port: Option<String>,
        #[arg(short, long, value_parser = clap::value_parser!(u32).range(1..))]
        baud: Option<u32>,
    },
    /// List detected serial ports and report whether system logs could be checked.
    Doctor,
}

pub fn run_cli(command: Commands, interactive: bool) -> Result<(), String> {
    match command {
        Commands::EnterBootloader {
            port,
            baud,
            boot_key_file,
            nonce,
        } => {
            let key = load_key_file(&boot_key_file).map_err(|error| error.to_string())?;
            let nonce = match nonce {
                Some(value) => u32::from_str_radix(value.trim_start_matches("0x"), 16)
                    .ok()
                    .filter(|value| *value != 0)
                    .ok_or("--nonce must be a non-zero 32-bit hexadecimal value")?,
                None => SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.subsec_nanos())
                    .unwrap_or(1)
                    .max(1),
            };
            let mut device = serialport::new(&port, baud)
                .timeout(Duration::from_millis(80))
                .open()
                .map_err(|error| format!("Cannot open {port}: {error}"))?;
            enter_bootloader(&mut *device, &key, nonce)
                .map_err(|error| format!("Bootloader entry failed: {error}"))?;
            println!(
                "{}",
                "Bootloader entry accepted; reconnect and query STATUS before flashing.".green()
            );
        }
        Commands::Connect { port, baud } => {
            if !interactive && (port.is_none() || baud.is_none()) {
                return Err("Non-interactive connections require both --port and --baud.".into());
            }
            println!("{}", "Starting device discovery...".cyan().bold());
            let selected_port = match port {
                Some(p) => p,
                None => {
                    let ports = available_ports().map_err(|error| {
                        format!("Failed to enumerate ports: {error}. Check driver or run doctor.")
                    })?;

                    if ports.is_empty() {
                        return Err("No serial ports found.".to_owned());
                    }

                    let mut options = Vec::new();
                    for p in &ports {
                        let mut desc = "Unknown Device".to_string();
                        if let serialport::SerialPortType::UsbPort(info) = &p.port_type {
                            desc = format!("USB PID:{:04x} VID:{:04x}", info.pid, info.vid);
                        }
                        options.push(format!("{} - {}", p.port_name, desc));
                    }

                    let choice = Select::new("Select device:", options)
                        .raw_prompt()
                        .map_err(|error| error.to_string())?;
                    ports[choice.index].port_name.clone()
                }
            };

            let selected_baud = match baud {
                Some(b) => b,
                None => Select::new("Select baud rate:", vec![115200, 9600, 460800, 921600])
                    .prompt()
                    .map_err(|error| error.to_string())?,
            };

            println!(
                "{} {} @ {} baud",
                "Selected device:".cyan(),
                selected_port.bold(),
                format!("{}", selected_baud).blue()
            );

            let pb = indicatif::ProgressBar::new_spinner();
            pb.enable_steady_tick(Duration::from_millis(120));
            pb.set_message(format!("Connecting to {} ...", selected_port));

            match serialport::new(&selected_port, selected_baud)
                .timeout(Duration::from_secs(3))
                .open()
            {
                Ok(_port) => {
                    pb.finish_with_message("Connection successful!");
                    println!("{}", "Device connected.".green());
                }
                Err(e) => {
                    pb.finish_with_message("Connection failed");
                    return Err(format!("Cannot connect to {selected_port}: {e}"));
                }
            }
        }
        Commands::Doctor => {
            println!("{}", "Troubleshooting system started...".magenta().bold());

            let ports =
                available_ports().map_err(|error| format!("Driver enumeration failed: {error}"));
            if let Ok(ports) = &ports {
                if ports.is_empty() {
                    println!("{}", "No serial devices detected".yellow());
                } else {
                    println!(
                        "{}",
                        format!("Driver check: {} devices found", ports.len()).green()
                    );
                    for port in ports {
                        println!(
                            "  - {} ({})",
                            port.port_name,
                            match port.port_type {
                                serialport::SerialPortType::UsbPort(_) => "USB",
                                serialport::SerialPortType::PciPort => "PCI",
                                serialport::SerialPortType::BluetoothPort => "Bluetooth",
                                serialport::SerialPortType::Unknown => "Unknown",
                            }
                        );
                    }
                }
            }

            println!();
            println!("{}", system_log_report());

            println!("{}", "Check if port is occupied.".yellow());
            return ports.map(|_| ());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn system_log_report() -> ColoredString {
    "System log not checked. Open Event Viewer and review Windows Logs > System.".yellow()
}

#[cfg(not(windows))]
fn system_log_report() -> ColoredString {
    let output = std::process::Command::new("dmesg")
        .args(["--level=err", "-t"])
        .output();
    match output {
        Ok(result) if result.status.success() => {
            let stdout = String::from_utf8_lossy(&result.stdout);
            let serial_errors: Vec<_> = stdout
                .lines()
                .filter(|line| {
                    let lower = line.to_lowercase();
                    lower.contains("usb") || lower.contains("serial") || lower.contains("tty")
                })
                .take(5)
                .collect();
            if serial_errors.is_empty() {
                "No serial errors in kernel log".green()
            } else {
                format!("Found kernel logs:\n  {}", serial_errors.join("\n  ")).yellow()
            }
        }
        Ok(_) | Err(_) => "Cannot read kernel log".yellow(),
    }
}

#[cfg(all(test, windows))]
#[test]
fn doctor_identifies_skipped_windows_log_check() {
    assert!(system_log_report().contains("System log not checked"));
}

#[cfg(test)]
#[test]
fn bootloader_propagates_key_file_errors_before_connecting() {
    let command = Commands::EnterBootloader {
        port: "unused".to_owned(),
        baud: 115200,
        boot_key_file: PathBuf::new(),
        nonce: None,
    };
    assert!(run_cli(command, false).is_err());
}
