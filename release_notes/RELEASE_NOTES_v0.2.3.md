# v0.2.3

## Highlights

### Correctness and Safety Fixes
- Serial/TCP/UDP logs now retain raw wire bytes instead of rewriting them through lossy UTF-8.
- Packet length fields are bounded to the frame payload; short or lying frames are rejected instead of underflowing or consuming checksum/tail bytes.
- Auto-reconnect stays armed after a healthy connect and is no longer disarmed by the TCP stale-link watchdog.
- TCP hostnames are resolved off the UI thread; connect and update checks run in workers.
- Emergency stop uses the same broadcast path from every E-stop button, and CANopen records an NMT stop frame without claiming a physical send.
- Serial/TCP/UDP TX queues are bounded (1024 messages): a stalled device now returns an error instead of growing memory without limit.

### Protocol and Data Integrity
- Modbus requests enforce standard quantity limits and address ranges; oversized register/coil writes are clamped and invalid requests disable Send.
- Modbus write responses no longer parse the echoed address as a byte count.
- RTU/TCP read responses feed the register table; Modbus TCP 0x0F byte layout is covered by tests.
- CSV cleaning keeps the header in place, deduplicates data rows only, and reports parse/column errors.
- JWT decode is reported as unverified until signature verification succeeds; auto-algorithm selection never trusts the token header.
- LLM gains are rejected when non-finite, negative, or above 1,000,000.

### Usability and Memory
- Preferences save atomically with unique temp files and recover from a last-known-good backup.
- Log file rotation replaces an existing `.1` backup on Windows; buffered flush avoids per-line file opens.
- Log list rendering is virtualized; charts are fed at the data source; time-series buffers are ring buffers.
- Presets persist across restarts; TCP host input accepts DNS names; switching connection targets disconnects the previous physical link.
- CAN/CAN FD and EtherCAT CoE are labeled as software frame builders/recorders, with no physical CAN backend.
- MCP is documented and wired as the separate `robot_control_mcp --stdio` binary; the misleading GUI start/stop, port, and token controls were removed.
- Tools suite tool count is computed from the active feature set instead of hard-coded.
- Twelve application pages share centralized navigation metadata; connection progress, cancellation, HEX validation, and tool keyboard cycling provide clearer operator feedback.
- Preference loading preserves environment API keys and in-progress inputs while retaining the legacy flat JSON format; UI scaling supports 80–250% and Optimized mode reduces animation work.
- Dependency advisories and yanked packages were remediated with targeted lockfile updates; audit exceptions are documented for the stdio-only MCP server and the chrono compatibility boundary.

## Fixes

- Fixed parser length underflow and checksum/tail boundary acceptance.
- Fixed log ring counters/byte accounting when performance profiles trim history.
- Fixed TCP client non-blocking writes ignoring the configured write timeout.
- Fixed `is_any_connected` hiding a running CAN link from reconnect/disconnect decisions.
- Fixed negative-timestamp paste detection in the timestamp converter.
- Fixed stale README/docs claims about CAN hardware, USB classes, MCP networking, menus, and protocol-analysis features.

## Verification

- [x] `cargo test --workspace` — 2280 passed, 0 failed
- [x] `cargo clippy --workspace --all-targets -- -D warnings` — clean
- [x] `cargo fmt --all -- --check` — clean
- [x] Docs cross-checked against the current menus, connection enum, MCP binary, and protocol pages
- [x] ./scripts/windows/task.ps1 preflight
  Passed with formatting, Clippy, 2280 debug/release tests, release builds, and rustdoc.
- [x] Local release artifact smoke checks completed
  Windows installer and portable ZIP generated from the final release binaries; SHA-256 checks passed.
- [x] GitHub release workflow verifies uploaded artifacts and checksums
  Release run 46618367026 completed successfully; all four release assets were downloaded and verified against checksums-sha256.txt.

## Migration Notes

- **Breaking (UI)**: MCP start/stop and port/token fields are removed from the GUI. Use
  `robot_control_mcp --stdio` with a client such as Zed.
- **Breaking (settings)**: legacy `mcp_port_text`/`mcp_token_text` keys are ignored; all other
  preferences remain backward compatible.