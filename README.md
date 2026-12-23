# NMRemove

NMRemove is a desktop app for Windows, Linux and macOS that finds and removes dependency folders and development caches such as `node_modules`, `.venv` and `__pycache__`. It scans directories in parallel and shows each match’s path, size and status.

## Download

Download the package for your operating system and processor (x64 or ARM64) from the [latest release](https://github.com/mraliscoder/NMRemove/releases/latest). Extract the archive on Linux or macOS.

## Usage

1. Use the current working directory, enter a different path, or click **Browse**.
2. Choose which directory names to look for under **Scan targets**, then click **Scan**.
3. Select one or more results and click **Remove**.
4. Review the paths and click **Remove permanently**.

**Deletion is permanent and bypasses the Recycle Bin or Trash.** NMRemove matches folders by name alone. Confirming removal deletes each selected folder and all its contents.

## Build from source

Install stable Rust and Cargo. Windows requires the MSVC C++ build tools and Windows SDK. macOS requires Xcode Command Line Tools. On Debian or Ubuntu, install the build dependencies with

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev libgl1-mesa-dev
```

From the project directory, run

```sh
cargo build --release --locked
```

The executable is in `target/release/`. On macOS, run `sh scripts/bundle-macos.sh` to create `NMRemove.app`.
