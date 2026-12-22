//! The privileged side: connects back to Anubis and serves its requests.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};

use anubis_disk::Disk;
use anubis_legit::checker::{self, CheckEvent, Report};
use anubis_legit::io::{AlignedBuffer, BlockDevice, VolumeBusy};

use crate::protocol::{self, BLOCK, ErrorCode, Hello, MAX_LEN, MAX_POINTS, Request, Response};
use crate::transport;

/// Why a request was not carried out.
#[derive(Debug)]
struct Refusal {
    code: ErrorCode,
    detail: String,
    volume: Option<String>,
}

impl Refusal {
    fn new(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
            volume: None,
        }
    }
}

impl From<Refusal> for Response {
    fn from(refusal: Refusal) -> Self {
        Response::Error {
            code: refusal.code,
            detail: refusal.detail,
            volume: refusal.volume,
        }
    }
}

/// Disks opened for writing, by path: their volumes stay unmounted until
/// they are released or the session ends.
type Writers = HashMap<String, BlockDevice>;

/// Runs the helper when the process was started as `<exe> --helper <endpoint> <token>`.
///
/// Returns the exit code to use, or `None` when the arguments do not ask
/// for the helper, in which case the program starts normally.
pub fn serve_from_args() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some(crate::HELPER_FLAG) {
        return None;
    }
    let (Some(endpoint), Some(token)) = (args.get(2), args.get(3)) else {
        eprintln!(
            "[anubis-helper] usage: {} <endpoint> <token>",
            crate::HELPER_FLAG
        );
        return Some(2);
    };
    // Interrupting the terminal that started Anubis must not stop a check
    // before it has restored the disk. The helper ends with the channel.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_IGN);
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
    Some(match serve(endpoint, token) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("[anubis-helper] {e}");
            1
        }
    })
}

/// Connects to Anubis, introduces itself, then answers requests until
/// Anubis closes the channel. Disks still open for writing are then closed
/// and their volumes mounted back.
pub(crate) fn serve(endpoint: &str, token: &str) -> std::io::Result<()> {
    let stream = transport::connect(endpoint)?;
    let mut writer = stream.try_clone()?;
    let hello = Hello {
        version: protocol::VERSION,
        token: token.to_string(),
    };
    send(&mut writer, &hello)?;

    let mut writers = Writers::new();
    for line in BufReader::new(stream).lines() {
        let line = line?;
        let response = match serde_json::from_str::<Request>(&line) {
            Ok(request) => handle(&request, &mut writers, |event| {
                // Anubis may be gone: the check goes on, to restore the disk.
                let _ = send(&mut writer, &Response::Progress { event });
            }),
            Err(e) => Refusal::new(ErrorCode::BadRequest, e.to_string()).into(),
        };
        send(&mut writer, &response)?;
    }
    Ok(())
}

fn send(writer: &mut impl Write, message: &impl serde::Serialize) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    writer.write_all(&line)?;
    writer.flush()
}

/// Answers a request; `progress` receives the events of a check.
fn handle(request: &Request, writers: &mut Writers, progress: impl FnMut(CheckEvent)) -> Response {
    // Dropping the device closes it and mounts the volumes back. A check
    // opens the disk itself, once its volumes are listed as mounted.
    if let Request::Release { path } | Request::Check { path, .. } = request {
        writers.remove(path);
    }
    if let Request::Release { .. } = request {
        return Response::Released;
    }
    let disks = anubis_disk::list_disks();
    let result = match request {
        Request::Probe { path } => check_disk(&disks, path, false).and_then(probe),
        Request::Read { path, offset, len } => check_range(*offset, *len)
            .and_then(|()| check_disk(&disks, path, false))
            .and_then(|disk| read(disk, writers, *offset, *len)),
        Request::Write { path, offset, data } => protocol::from_hex(data)
            .ok_or_else(|| Refusal::new(ErrorCode::BadRequest, "data is not hexadecimal"))
            .and_then(|bytes| {
                check_range(*offset, bytes.len() as u64)?;
                let disk = check_disk(&disks, path, true)?;
                write(disk, writers, *offset, &bytes)
            }),
        Request::Check { path, points } => check_disk(&disks, path, true)
            .and_then(|disk| check(disk, *points, progress))
            .map(|report| Response::Checked { report }),
        Request::Release { .. } => unreachable!("answered above"),
    };
    result.unwrap_or_else(Response::from)
}

/// Only whole disks of this machine are reachable, and a system disk only for reading.
fn check_disk<'a>(disks: &'a [Disk], path: &str, write: bool) -> Result<&'a Disk, Refusal> {
    let disk = disks.iter().find(|d| d.path == path).ok_or_else(|| {
        Refusal::new(
            ErrorCode::NotAllowed,
            format!("{path} is not a whole disk of this machine"),
        )
    })?;
    if write && disk.system {
        return Err(Refusal::new(
            ErrorCode::NotAllowed,
            format!("{path} hosts the OS or Anubis: writing is refused"),
        ));
    }
    Ok(disk)
}

fn check_range(offset: u64, len: u64) -> Result<(), Refusal> {
    if len == 0 || len > MAX_LEN || offset % BLOCK != 0 || len % BLOCK != 0 {
        return Err(Refusal::new(
            ErrorCode::BadRequest,
            format!("offset and length must be multiples of {BLOCK}, length at most {MAX_LEN}"),
        ));
    }
    Ok(())
}

fn io_error(e: std::io::Error) -> Refusal {
    Refusal::new(refusal_code(&e), e.to_string())
}

/// An error from anubis-legit: a volume in use, or the OS error it wraps, if
/// any, decides the code.
fn device_error(e: anyhow::Error) -> Refusal {
    if let Some(busy) = e.downcast_ref::<VolumeBusy>() {
        return Refusal {
            volume: Some(busy.volume.clone()),
            ..Refusal::new(ErrorCode::Busy, format!("{e:#}"))
        };
    }
    let code = e
        .chain()
        .find_map(|cause| cause.downcast_ref::<std::io::Error>())
        .map_or(ErrorCode::Io, refusal_code);
    Refusal::new(code, format!("{e:#}"))
}

/// On macOS, `EPERM` on a raw disk means missing Full Disk Access: the helper
/// runs as root, and macOS checks its own executable, not the app that
/// started it.
fn refusal_code(e: &std::io::Error) -> ErrorCode {
    // EPERM is 1 on macOS; libc is not a dependency on Windows.
    if cfg!(target_os = "macos") && e.raw_os_error() == Some(1) {
        ErrorCode::DiskAccess
    } else {
        ErrorCode::Io
    }
}

/// Reads open the device read-only: no lock, no unmount.
fn probe(disk: &Disk) -> Result<Response, Refusal> {
    std::fs::File::open(&disk.path).map_err(io_error)?;
    Ok(Response::Probed {
        size_bytes: disk.size_bytes,
    })
}

/// A disk open for writing is read through the same device, so that the
/// answer reflects what was written, whatever the OS caches.
fn read(disk: &Disk, writers: &mut Writers, offset: u64, len: u64) -> Result<Response, Refusal> {
    let mut buffer = AlignedBuffer::new(len as usize, BLOCK as usize);
    if let Some(device) = writers.get_mut(&disk.path) {
        device
            .read_sector(offset, &mut buffer)
            .map_err(device_error)?;
    } else {
        let mut file = std::fs::File::open(&disk.path).map_err(io_error)?;
        file.seek(SeekFrom::Start(offset)).map_err(io_error)?;
        file.read_exact(buffer.as_mut_slice()).map_err(io_error)?;
    }
    Ok(Response::Data {
        data: protocol::to_hex(buffer.as_slice()),
    })
}

/// Writes go through anubis-legit, which unmounts the disk's volumes (locks
/// them on Windows) when it opens the disk. The disk stays open for the
/// next writes.
fn write(
    disk: &Disk,
    writers: &mut Writers,
    offset: u64,
    bytes: &[u8],
) -> Result<Response, Refusal> {
    let device = match writers.entry(disk.path.clone()) {
        std::collections::hash_map::Entry::Occupied(open) => open.into_mut(),
        std::collections::hash_map::Entry::Vacant(slot) => {
            slot.insert(BlockDevice::open_disk(disk).map_err(device_error)?)
        }
    };
    let mut buffer = AlignedBuffer::new(bytes.len(), BLOCK as usize);
    buffer.as_mut_slice().copy_from_slice(bytes);
    device.write_sector(offset, &buffer).map_err(device_error)?;
    Ok(Response::Written)
}

/// Runs the authenticity check. The disk is closed and its volumes mounted
/// back on return.
fn check(disk: &Disk, points: u32, progress: impl FnMut(CheckEvent)) -> Result<Report, Refusal> {
    // Checkpoints must not share a block, or they would overwrite each other.
    if points == 0 || points > MAX_POINTS || u64::from(points) > disk.size_bytes / BLOCK {
        return Err(Refusal::new(
            ErrorCode::BadRequest,
            format!("between 1 and {MAX_POINTS} points, at most one per block"),
        ));
    }
    #[cfg(unix)]
    let _lock = lock_disk(disk)?;
    let mut device = BlockDevice::open_disk(disk).map_err(device_error)?;
    checker::run_spot_check(&mut device, points, progress).map_err(device_error)
}

/// One check at a time on a disk, across helpers: the helper of an Anubis
/// closed during a check is still restoring it, and a second check would
/// save its markers as the original data. On Windows the volume locks do this.
#[cfg(unix)]
fn lock_disk(disk: &Disk) -> Result<std::fs::File, Refusal> {
    use std::os::fd::AsRawFd;
    let name: String = disk
        .id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(format!("/var/run/anubis-{name}.lock"))
        .map_err(|e| Refusal::new(ErrorCode::Io, format!("disk lock: {e}")))?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(Refusal {
            volume: Some(disk.id.clone()),
            ..Refusal::new(ErrorCode::Busy, "another check is running on this disk")
        });
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anubis_disk::Bus;

    fn disk(path: &str, system: bool) -> Disk {
        Disk {
            id: path.into(),
            path: path.into(),
            model: String::new(),
            size_bytes: 1 << 30,
            bus: Bus::Usb,
            removable: true,
            system,
            partitions: Vec::new(),
        }
    }

    #[test]
    fn only_listed_disks_are_reachable() {
        let disks = [disk("/dev/sda", true), disk("/dev/sdb", false)];
        assert!(check_disk(&disks, "/dev/sdb", true).is_ok());
        assert!(
            check_disk(&disks, "/dev/sda", false).is_ok(),
            "reading a system disk is fine"
        );
        let refused = |path, write| check_disk(&disks, path, write).unwrap_err().code;
        assert_eq!(refused("/dev/sda", true), ErrorCode::NotAllowed);
        assert_eq!(refused("/dev/sdb1", false), ErrorCode::NotAllowed);
        assert_eq!(refused("/etc/passwd", false), ErrorCode::NotAllowed);
    }

    #[test]
    fn ranges_are_aligned_and_bounded() {
        assert!(check_range(0, BLOCK).is_ok());
        assert!(check_range(BLOCK * 10, MAX_LEN).is_ok());
        assert!(check_range(1, BLOCK).is_err());
        assert!(check_range(0, 512).is_err());
        assert!(check_range(0, 0).is_err());
        assert!(check_range(0, MAX_LEN + BLOCK).is_err());
    }

    #[test]
    fn malformed_writes_are_refused_before_touching_a_disk() {
        let bad_hex = Request::Write {
            path: "/dev/none".into(),
            offset: 0,
            data: "xyz".into(),
        };
        let mut writers = Writers::new();
        assert!(matches!(
            handle(&bad_hex, &mut writers, |_| {}),
            Response::Error {
                code: ErrorCode::BadRequest,
                ..
            }
        ));
        let short = Request::Write {
            path: "/dev/none".into(),
            offset: 0,
            data: "00".repeat(512),
        };
        assert!(matches!(
            handle(&short, &mut writers, |_| {}),
            Response::Error {
                code: ErrorCode::BadRequest,
                ..
            }
        ));
        assert!(writers.is_empty());
    }

    #[test]
    fn missing_full_disk_access_is_told_apart_on_macos() {
        let eperm = std::io::Error::from_raw_os_error(1);
        let expected = if cfg!(target_os = "macos") {
            ErrorCode::DiskAccess
        } else {
            ErrorCode::Io
        };
        assert_eq!(refusal_code(&eperm), expected);
        // Wrapped by anubis-legit with context, the OS error still decides.
        let wrapped = anyhow::Error::new(eperm).context("cannot open /dev/rdisk4");
        assert_eq!(device_error(wrapped).code, expected);
        let other = std::io::Error::from_raw_os_error(5);
        assert_eq!(refusal_code(&other), ErrorCode::Io);
        assert_eq!(
            device_error(anyhow::anyhow!("no OS error")).code,
            ErrorCode::Io
        );
    }

    #[test]
    fn checks_are_bounded_and_refused_on_unknown_disks() {
        let code = |points| {
            check(&disk("/dev/none", false), points, |_| {})
                .unwrap_err()
                .code
        };
        assert_eq!(code(0), ErrorCode::BadRequest);
        assert_eq!(code(MAX_POINTS + 1), ErrorCode::BadRequest);
        let mut tiny = disk("/dev/none", false);
        tiny.size_bytes = 8 * BLOCK;
        assert_eq!(
            check(&tiny, 9, |_| {}).unwrap_err().code,
            ErrorCode::BadRequest
        );
        let unknown = Request::Check {
            path: "/dev/none".into(),
            points: 8,
        };
        assert!(matches!(
            handle(&unknown, &mut Writers::new(), |_| {}),
            Response::Error {
                code: ErrorCode::NotAllowed,
                ..
            }
        ));
    }

    #[test]
    fn releasing_a_disk_that_is_not_open_is_harmless() {
        let release = Request::Release {
            path: "/dev/none".into(),
        };
        assert_eq!(
            handle(&release, &mut Writers::new(), |_| {}),
            Response::Released
        );
    }
}
