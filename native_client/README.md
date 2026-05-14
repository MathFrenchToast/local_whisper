# Native Rust Client for Local Whisper

This is a high-performance, stable native client for the Local Whisper project.
It replaces the Python tray client to solve stability issues on Linux (UI freezes, sleep/lock bugs) and provides a better experience on Windows.

## Features
- **Native Stability**: No X11/Wayland conflicts during lock/sleep.
- **Low Latency**: Direct audio capture via CPAL (ALSA/PipeWire/WASAPI).
- **Lightweight**: ~3MB binary, low CPU/RAM usage.
- **Global Hotkey**: Uses F8 (via `global-hotkey` crate).
- **Auto-Reconnect**: Automatically handles network/sleep interruptions.

## Building and Running

### Prerequisites
Ensure you have installed the system dependencies (see main project README).

### Run in Development
```bash
cargo run
```

### Build for Release
```bash
cargo build --release
```
The executable will be located at `target/release/native_client`.

## Cross-Platform
This code is 100% portable and can be compiled on Windows without modification.
