# Administrator rights for raw disk access

*English · [Français](privileges.fr.md)*

Reading or writing a disk directly (`/dev/rdisk4`, `/dev/sdb`, `\\.\PhysicalDrive1`) needs root or Administrator rights. Exploring, checking authenticity and wiping all need it; showing the disk list does not.

## Decision

The interface runs as the user. The first time it needs raw access, Anubis starts **its own executable again in helper mode** (`--anubis-helper`) with administrator rights, through the system prompt:

| Platform | Prompt |
|---|---|
| macOS | `osascript … with administrator privileges`: the system password dialog, with Anubis's reason |
| Linux | `pkexec`: the desktop's polkit dialog |
| Windows | `ShellExecuteEx` with `runas`: the UAC prompt |

Already running as root, Anubis starts the helper without a prompt.

The helper connects back to Anubis, introduces itself, then serves requests (`crates/anubis-helper/src/protocol.rs`) until Anubis closes the channel or quits. **One prompt per session.**

The DiskLegit CLI is unchanged: it is run with `sudo` or as Administrator.

## The channel

- **Anubis listens, the helper connects.** The helper only obeys the endpoint it was told to dial.
  - Unix: a socket in a fresh directory readable by the user alone (`0700`).
  - Windows: a named pipe created as the first and only instance of a random name, refusing remote clients.
- **The helper proves it is the process Anubis started**: its first message carries a random token (from the system's secure random source) that Anubis passed on its command line.
- **Messages** are one JSON document per line, with a protocol version checked at connection.

## What the helper accepts

Whatever it is asked, the helper:
- only reaches **whole disks listed by `anubis-disk`**, never a partition or another file;
- **never writes to a system disk** (the disk of the OS or of Anubis), checked again on its side;
- only reads and writes aligned 4 KiB blocks, at most 1 MiB per request;
- opens a disk read-only to read: no lock, no unmount.

Writes go through `anubis-legit`. The first write to a disk unmounts all its volumes (on Windows, locks and dismounts them); the disk then stays open for the next writes, and its volumes are mounted back on `release` or when the session ends. A volume in use, held open by a program, stops the write with a message that names it: nothing is written.

The authenticity check runs entirely in the helper (`check`), which streams its progress. It keeps the original blocks in memory and writes them back at the end, so once started it **goes on until the disk is restored**, even when Anubis is closed or its terminal interrupted. Only one check at a time can run on a disk, even across two launches of Anubis: a second one would take the first one's test data for the original. A power cut or an unplugged disk can still leave test data behind.

## Options considered

| Option | Kept? | Why |
|---|---|---|
| Whole app as Administrator | No | The web view would run as root, which macOS discourages and many Linux desktops (Wayland) refuse; the prompt would come even just to look. |
| **Helper started on demand** | **Yes** | Small privileged part, the same model on the three platforms, no signing or installation, and long operations (the authenticity check, wiping) can finish in the helper even if the interface crashes. |
| Installed system service (`SMAppService`, systemd, Windows service) | Later | No prompt after installation, but needs an Apple Developer ID signature and notarization on macOS, keeps a root service running at all times, and is the heaviest to maintain. The protocol would stay the same. |
| Open one device at a time (`authopen` on macOS, udisks2 on Linux) | No | No equivalent on Windows, and a prompt for each operation. |

## Trade-offs

- **Same executable rather than a separate binary.** Nothing extra to bundle, and the helper always matches the interface's version. In helper mode the program never starts the window or the web view; the privileged code is `anubis-helper`. A separate binary remains possible: only the launch would change.
- **The token is visible** to the user's own processes on the command line. It guards against another process taking the helper's place by mistake, not against malware running as the user, which could show the same prompt anyway.
- **macOS shows a generic dialog** ("osascript wants to make changes") with Anubis's reason, as long as the app is not signed.
- **macOS also needs Full Disk Access for Anubis**, for every disk, external ones included: administrator rights alone get `Operation not permitted`. Started through `osascript`, the helper belongs to no app: macOS checks the helper's own executable, which is Anubis's. The user allows Anubis once in System Settings ▸ Privacy & Security ▸ Full Disk Access; when it is missing, the helper reports `disk_access`, and the interface says what to do and opens that pane. macOS never asks for this access by itself.
  - Under `sudo` the helper belongs to the terminal instead, so it works when the terminal has Full Disk Access.
  - Without a stable signature, a new build of Anubis may lose the access and need it again.
- **Linux needs polkit** and a polkit agent, present on desktop environments. Without them, the interface says that administrator rights are unavailable.
