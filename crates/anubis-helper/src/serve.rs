//! The privileged side: connects back to Anubis and serves its requests.

use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};

use anubis_disk::Disk;
use anubis_legit::io::{AlignedBuffer, BlockDevice};

use crate::protocol::{self, BLOCK, ErrorCode, Hello, MAX_LEN, Request, Response};
use crate::transport;

type Refusal = (ErrorCode, String);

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
/// Anubis closes the channel.
pub(crate) fn serve(endpoint: &str, token: &str) -> std::io::Result<()> {
    let stream = transport::connect(endpoint)?;
    let mut writer = stream.try_clone()?;
    let hello = Hello {
        version: protocol::VERSION,
        token: token.to_string(),
    };
    send(&mut writer, &hello)?;

    for line in BufReader::new(stream).lines() {
        let line = line?;
        let response = match serde_json::from_str::<Request>(&line) {
            Ok(request) => handle(&request),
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

fn handle(request: &Request) -> Response {
    let disks = anubis_disk::list_disks();
    let result = match request {
        Request::Probe { path } => check_disk(&disks, path, false).and_then(probe),
        Request::Read { path, offset, len } => check_range(*offset, *len)
            .and_then(|()| check_disk(&disks, path, false))
            .and_then(|disk| read(disk, *offset, *len)),
        Request::Write { path, offset, data } => protocol::from_hex(data)
            .ok_or((ErrorCode::BadRequest, "data is not hexadecimal".to_string()))
            .and_then(|bytes| {
                check_range(*offset, bytes.len() as u64)?;
                let disk = check_disk(&disks, path, true)?;
                write(disk, *offset, &bytes)
            }),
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

fn io_error(e: impl std::fmt::Display) -> Refusal {
    (ErrorCode::Io, e.to_string())
}

/// Reads open the device read-only: no lock, no unmount.
fn probe(disk: &Disk) -> Result<Response, Refusal> {
    std::fs::File::open(&disk.path).map_err(io_error)?;
    Ok(Response::Probed {
        size_bytes: disk.size_bytes,
    })
}

fn read(disk: &Disk, offset: u64, len: u64) -> Result<Response, Refusal> {
    let mut file = std::fs::File::open(&disk.path).map_err(io_error)?;
    let mut buffer = AlignedBuffer::new(len as usize, BLOCK as usize);
    file.seek(SeekFrom::Start(offset)).map_err(io_error)?;
    file.read_exact(buffer.as_mut_slice()).map_err(io_error)?;
    Ok(Response::Data {
        data: protocol::to_hex(buffer.as_slice()),
    })
}

/// Writes go through anubis-legit, which locks the disk's volumes on Windows.
fn write(disk: &Disk, offset: u64, bytes: &[u8]) -> Result<Response, Refusal> {
    let mut device = BlockDevice::open_disk(disk).map_err(|e| io_error(format!("{e:#}")))?;
    let mut buffer = AlignedBuffer::new(bytes.len(), BLOCK as usize);
    buffer.as_mut_slice().copy_from_slice(bytes);
    device
        .write_sector(offset, &buffer)
        .map_err(|e| io_error(format!("{e:#}")))?;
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
        assert!(matches!(
            handle(&bad_hex),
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
            handle(&short),
            Response::Error {
                code: ErrorCode::BadRequest,
                ..
            }
        ));
    }
}
