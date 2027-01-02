# v0.3.1

## Highlights

- The Windows builds of Robot Control and Rust Tools Suite now open a native GPUI 0.3 workbench. The shared `desktop_ui` crate provides window sizing, keyboard focus navigation, and light and dark palettes.
- Robot Control lets you select a serial port and baud rate, start or stop the control loop, and review traffic. The current trace shows up to 240 recent samples and leaves gaps at non-finite readings. Open the full workspace for protocol analysis and controller tuning.
- Rust Tools Suite can process clipboard or file input for checksums, JSON, logs, URL encoding, time conversion, Base64, CSV, and regular expressions. The UUID generator accepts a pasted count from 1 to 1,000. Copy or save the result, or continue in the full editor with the selected tool and its data.

## Fixes

- Simulation cancellation preserves actual progress, parameter scans report completed points, and background polling receives results after leaving the simulation page. Starting a run or scan clears its previous output and isolates its channels.
- Simulation rejects time steps that overflow the nanosecond representation. Serial telemetry rejects non-finite fields, and position commands reject non-finite values or values that overflow the wire format.
- Offline help chapter links resolve to the generated index pages. Links to repository files and the issue tracker use explicit GitHub destinations. The generated edit links target the matching sources on `develop`.
- Connection fault translations remain available in builds without the GPUI workbench.
- The full editor dashboard uses compact connection indicators, channel and self-check counts, and statistics that adapt to the available width. NN Tuning puts training controls and record counts first, collapses network details, and shows the loss chart only when records exist. LLM configuration fields stack in narrow windows.
- Document tabs in the full editor retain independent scroll positions, so switching pages no longer applies another page's scroll offset.
- Emergency stop stays latched when serial telemetry arrives and is cleared only by an explicit restart. Stop commands retain priority when normal queues are full, and CAN simulation uses the shared broadcast encoder.
- Robot Control waits for a connection result before reporting success. Rescans preserve the active serial target, changing a target cancels its pending retries, and paused reconnects can resume. Cancelling a queued connection signals its I/O worker to stop.
- Robot Control confirms manual saves after writing the preferences file, retries failed writes, and drains pending writes on exit. Unchanged settings skip the next save interval.
- The MCP server counts calls across all seven tools. History queries return the most recent 500 states or 200 packets in chronological order. PID changes through stdio affect the in-memory session only.
- Local HTTP mock tests cover the LLM request format, successful response parsing, and rejection of invalid responses or gains. Real provider availability still requires a configured endpoint, model, and valid credentials.
- NN and LLM tuning apply only a successfully generated, validated suggestion. Before one exists, apply buttons stay disabled and suggestion cells show placeholders. Failed requests preserve the previous valid suggestion; valid zero gains remain supported.
- Rust Tools Suite keeps whitespace-only decoder output, sizes full-editor tabs to their labels, and reports startup errors. Both `--doctor` and `doctor` run diagnostics in CLI builds and report whether system logs were checked.
- Release rehearsal checks the candidate commit, packaged offline help, CLI and MCP entry points, and all four package checksums before tagging. Windows NSIS and Linux DEB packages receive installation and removal smoke checks on their runners. All three macOS executables include Intel and Apple silicon architectures; Apple silicon and Intel runners test the same universal archive. Rehearsal skips both release and failure-draft publication.
- Windows NSIS packages include offline help and remove only installed files during uninstall, preserving additional user files. IExpress keeps its per-user installation behavior and supports `install.ps1 -NoLaunch` for installation checks without opening the application. Windows packaging retains four numeric version fields for NSIS and the explicit `--skip-docs` option.
- Linux DEB payloads use root ownership for every file and directory. Rehearsal verifies archive ownership before installing the package.

## Verification

- [x] ./scripts/windows/task.ps1 preflight
- [x] Local release artifact smoke checks completed
- [x] GitHub release workflow verifies uploaded artifacts and checksums

## Migration Notes

- Windows desktop builds with GPUI require Rust 1.89 or later for the locked `smol_str 0.3.7` dependency. The local verification toolchain is Rust 1.101.0 for `x86_64-pc-windows-msvc`.
- Run `robot_control_rust.exe --classic` or `rust_tools_suite.exe --classic` to open the eframe editor directly. Linux, macOS, and desktop builds without the `gpui` feature start in that editor.
- On Windows, switching from the workbench to the full editor passes the running application state to the editor. Closing the workbench ends the session. Restart the application to return to the workbench.
- JWT inspection and AT32 bootloader operations use the full tools editor. Windows packages keep `rust_tools_suite.exe` as a GUI application and provide `rust_tools_suite_cli.exe` for `--help`, `connect`, and `doctor`. Linux and macOS use `rust_tools_suite` for both GUI and CLI. The separate `robot_control_mcp --stdio` entry point remains available.
