# Anubis

*English · [Français](README.fr.md)*

A disk intervention terminal: explore volumes the host OS cannot read, check that a disk does not lie about its capacity, and wipe it properly. Keyboard-only interface.

## Layout

| Folder | Role |
|---|---|
| `crates/anubis-disk` | Device model: disks, partitions, volumes, mount points and the system disk lock, on macOS, Linux and Windows |
| `crates/anubis-helper` | Raw disk access with administrator rights, started through the system prompt ([why and how](docs/privileges.md)) |
| `crates/anubis-i18n` | String catalog shared by the core and the UI (English first, French translation) |
| `crates/anubis-legit` | Counterfeit drive detection (formerly DiskLegit): library + `disklegit` CLI |
| `app/src-tauri` | Desktop app (Tauri 2, frameless window) |
| `app/ui` | Interface (`index.html`) |

## Run

```bash
cargo run -p anubis                     # the app, on this machine's disks
cargo run -p anubis -- --demo           # the app on simulated disks, for UI development
cargo run -p anubis-legit               # the DiskLegit CLI (sudo for a real check)
cargo run -p anubis-disk --example list_disks   # disks, partitions and mount points
cargo run -p anubis-helper --example raw_block -- read <disk>   # raw access through the system prompt
```

The interface also opens in a browser, in demo mode: serve the repository root (`python3 -m http.server`), then open `/app/ui/` (`?lang=fr` forces French). Its strings come from `crates/anubis-i18n/locales`.

## Keyboard

`↑↓ ←→` navigate · `⏎` confirm · `Esc` back · `1-3` menu shortcuts · `R` (disk lists) scan again · `L` (menu) language · `F3` frame counter

## Language

English by default, whatever the system language. Press `L` in the menu to switch to French; the choice is saved in `<config dir>/anubis/language` (`~/Library/Application Support` on macOS, `%APPDATA%` on Windows, `~/.config` on Linux) and also applies to the CLI. `ANUBIS_LANG=fr` or `ANUBIS_LANG=en` overrides it for one run. In the browser demo the choice is kept in the browser.

## Status

- Real: the disk list with partitions, filesystems and mount points, and the system disk lock (the disk of the OS and the disk Anubis runs from, every partition included). The interface shows each disk with its volume names, model, main filesystem, usage and support by the host.
- Real: administrator rights, asked through the system prompt the first time a disk of this machine needs raw access, once per session.
- Real: the authenticity check from the interface, with live progress and the real capacity of a counterfeit disk. It cannot be cancelled yet.
- Simulated: exploring, wiping. They only run on the simulated disks (`--demo` or a browser) and refuse a disk of this machine.
