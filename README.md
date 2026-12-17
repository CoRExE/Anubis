# Anubis

*English · [Français](README.fr.md)*

A disk intervention terminal: explore volumes the host OS cannot read, check that a disk does not lie about its capacity, and wipe it properly. Keyboard-only interface.

## Layout

| Folder | Role |
|---|---|
| `crates/anubis-i18n` | String catalog shared by the core and the UI (English first, French translation) |
| `crates/anubis-legit` | Counterfeit drive detection (formerly DiskLegit): library + `disklegit` CLI |
| `app/src-tauri` | Desktop app (Tauri 2, frameless window) |
| `app/ui` | Interface (`index.html`) |

## Run

```bash
cargo run -p anubis                     # the app
cargo run -p anubis-legit               # the DiskLegit CLI (sudo for a real check)
cargo run -p anubis-legit --example list_drives
```

The interface also opens in a browser, in demo mode: serve the repository root (`python3 -m http.server`), then open `/app/ui/` (`?lang=fr` for French). Its strings come from `crates/anubis-i18n/locales`.

## Keyboard

`↑↓ ←→` navigate · `⏎` confirm · `Esc` back · `1-3` menu shortcuts · `D` (menu) live system / demo · `F3` frame counter

## Language

The interface and the messages are in English by default, and in French when the system is. `ANUBIS_LANG=fr` or `ANUBIS_LANG=en` forces the language.

## Status

- Real: the drive list and the system disk lock (the OS disk and the disk Anubis runs from).
- Simulated: exploring, the authenticity check from the interface, wiping.
