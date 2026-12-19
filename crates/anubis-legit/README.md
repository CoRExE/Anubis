# DiskLegit 🕵️‍♂️🔍

*English · [Français](README.fr.md)*

**DiskLegit** is a command-line tool written in Rust that detects counterfeit USB sticks and drives (capacity spoofing).
Unlike the usual tools, which write the whole disk (a destructive and very slow process), DiskLegit uses a **non-destructive spot-checking** algorithm.

## 🚀 Features

* **Smart spot-checking:** checks a device's real capacity in seconds by writing only to strategic checkpoints.
* **Non-destructive:** backs up each block's original content before the test and restores it right after. You keep your data.
* **Cross-platform:**
  * 🐧 **Linux** (native `/dev/sdX` and `/dev/nvmeX` support; mounted partitions are unmounted for the test and mounted back after)
  * 🍏 **macOS** (native support through `/dev/rdiskX`; volumes are unmounted for the test and mounted back after)
  * 🪟 **Windows** (native support through the physical drive `\\.\PhysicalDriveN`, after locking and dismounting each of its volumes with `FSCTL_LOCK_VOLUME`)
* **Clear interface:** progress bars, interactive menus and coloured reports.

## 🛠️ How it works

Counterfeit USB sticks ("fake flash") are programmed to lie to the operating system about their capacity (e.g. 2 TB when they hold a 32 GB chip). Writing beyond 32 GB overwrites older data in a loop, corrupting files.

**DiskLegit** bypasses the filesystem with **Direct I/O** (low-level access). It runs a three-phase pass that defeats the wrap-around:
1. **Injection:** writes random 4 KB markers at regular intervals across the whole advertised capacity.
2. **Verification:** reads every marker back to check whether it matches or was corrupted or overwritten by the lying firmware.
3. **Restoration:** puts back the original data saved in memory beforehand.

If checkpoints fail, DiskLegit computes the memory chip's **true capacity** precisely.

## 📦 Build & install

Make sure [Rust](https://www.rust-lang.org/) is installed on your machine.

### Linux / macOS
```bash
cargo build --release
sudo ./target/release/disklegit
```
*(`sudo` is required for direct access to block devices)*

### Windows
You can build natively on Windows, or cross-compile from Linux/macOS with `mingw-w64`.
```bash
# Add the Windows target
rustup target add x86_64-pc-windows-gnu

# Build
cargo build --release --target x86_64-pc-windows-gnu
```
Then run `disklegit.exe` in a terminal opened as **Administrator**.

## Language

Messages are in English by default, whatever the system language. They follow the language chosen in the Anubis app (`L` in the menu); `ANUBIS_LANG=fr` or `ANUBIS_LANG=en` overrides it for one run.

## ⚠️ Safety warning

Although DiskLegit restores the modified blocks immediately, a sudden power cut or unplugging the stick during the microsecond of the test can corrupt a single block (4 KB). The risk is tiny, but do not use the tool on a disk holding critical data without a backup.

## 📄 License
This project is open source.
