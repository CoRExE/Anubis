//! The privileged side: connects back to Anubis and serves its requests.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};

use anubis_disk::Disk;
use anubis_legit::io::{AlignedBuffer, BlockDevice};

use crate::protocol::{self, BLOCK, ErrorCode, Hello, MAX_LEN, Request, Response};
use crate::transport;

type Refusal = (ErrorCode, String);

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
            Ok(request) => handle(&request, &mut writers),
            Err(e) => error(ErrorCode::BadRequest, e.to_string()),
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

fn error(code: ErrorCode, detail: impl Into<String>) -> Response {
    Response::Error {
        code,
        detail: detail.into(),
    }
}

fn handle(request: &Request, writers: &mut Writers) -> Response {
    if let Request::Release { path } = request {
        // Dropping the device closes it and mounts the volumes back.
        writers.remove(path);
        return Response::Released;
    }
    let disks = anubis_disk::list_disks();
    let result = match request {
        Request::Probe { path } => check_disk(&disks, path, false).and_then(probe),
        Request::Read { path, offset, len } => check_range(*offset, *len)
            .and_then(|()| check_disk(&disks, path, false))
            .and_then(|disk| read(disk, writers, *offset, *len)),
        Request::Write { path, offset, data } => protocol::from_hex(data)
            .ok_or((ErrorCode::BadRequest, "data is not hexadecimal".to_string()))
            .and_then(|bytes| {
                check_range(*offset, bytes.len() as u64)?;
                let disk = check_disk(&disks, path, true)?;
                write(disk, writers, *offset, &bytes)
            }),
        Request::Release { .. } => unreachable!("answered above"),
    };
    result.unwrap_or_else(|(code, detail)| error(code, detail))
}

/// Only whole disks of this machine are reachable, and a system disk only for reading.
fn check_disk<'a>(disks: &'a [Disk], path: &str, write: bool) -> Result<&'a Disk, Refusal> {
    let disk = disks.iter().find(|d| d.path == path).ok_or((
        ErrorCode::NotAllowed,
        format!("{path} is not a whole disk of this machine"),
    ))?;
    if write && disk.system {
        return Err((
            ErrorCode::NotAllowed,
            format!("{path} hosts the OS or Anubis: writing is refused"),
        ));
    }
    Ok(disk)
}

fn check_range(offset: u64, len: u64) -> Result<(), Refusal> {
    if len == 0 || len > MAX_LEN || offset % BLOCK != 0 || len % BLOCK != 0 {
        return Err((
            ErrorCode::BadRequest,
            format!("offset and length must be multiples of {BLOCK}, length at most {MAX_LEN}"),
        ));
    }
    Ok(())
}

fn io_error(e: std::io::Error) -> Refusal {
    (refusal_code(&e), e.to_string())
}

/// An error from anubis-legit: the OS error it wraps, if any, decides the code.
fn device_error(e: anyhow::Error) -> Refusal {
    let code = e
        .chain()
        .find_map(|cause| cause.downcast_ref::<std::io::Error>())
        .map_or(ErrorCode::Io, refusal_code);
    (code, format!("{e:#}"))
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
        let refused = |path, write| check_disk(&disks, path, write).unwrap_err().0;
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
            handle(&bad_hex, &mut writers),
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
            handle(&short, &mut writers),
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
        assert_eq!(device_error(wrapped).0, expected);
        let other = std::io::Error::from_raw_os_error(5);
        assert_eq!(refusal_code(&other), ErrorCode::Io);
        assert_eq!(
            device_error(anyhow::anyhow!("no OS error")).0,
            ErrorCode::Io
        );
    }

    #[test]
    fn releasing_a_disk_that_is_not_open_is_harmless() {
        let release = Request::Release {
            path: "/dev/none".into(),
        };
        assert_eq!(handle(&release, &mut Writers::new()), Response::Released);
    }
}
