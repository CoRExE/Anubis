//! Messages between Anubis and its helper: one JSON document per line.
//!
//! The helper speaks first with a [`Hello`]; then Anubis sends a
//! [`Request`] and the helper answers each one with a [`Response`]. A
//! [`Request::Check`] is answered by its progress first.

use anubis_legit::checker::{CheckEvent, Report};
use serde::{Deserialize, Serialize};

/// Bumped whenever a message changes shape.
pub const VERSION: u32 = 4;

/// Offsets and lengths of raw access are multiples of this size: raw
/// devices refuse unaligned access on macOS and Windows.
pub const BLOCK: u64 = 4096;

/// Largest read or write in one request.
pub const MAX_LEN: u64 = 1 << 20;

/// Most checkpoints in one authenticity check: their original content is
/// kept in memory.
pub const MAX_POINTS: u32 = 1 << 14;

/// First message of the helper: proves it is the process Anubis started.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub version: u32,
    pub token: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Opens a disk for reading, to check that raw access works.
    Probe { path: String },
    /// Reads `len` bytes at `offset`.
    Read { path: String, offset: u64, len: u64 },
    /// Writes `data` (hexadecimal) at `offset`. Refused on a system disk.
    ///
    /// The first write unmounts the disk's volumes; the disk stays open and
    /// unmounted for the next writes, until [`Request::Release`] or the end
    /// of the session.
    Write {
        path: String,
        offset: u64,
        data: String,
    },
    /// Closes a disk opened for writing and mounts its volumes back.
    Release { path: String },
    /// Runs the authenticity check on `points` checkpoints: a series of
    /// [`Response::Progress`], then [`Response::Checked`] or an error.
    /// Refused on a system disk.
    ///
    /// Once started, the check always goes on until the original data is
    /// restored, even when Anubis is gone.
    Check { path: String, points: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Response {
    Probed {
        size_bytes: u64,
    },
    /// Bytes read, in hexadecimal.
    Data {
        data: String,
    },
    Written,
    Released,
    Progress {
        event: CheckEvent,
    },
    /// The check is over, the disk closed and its volumes mounted back.
    Checked {
        report: Report,
    },
    Error {
        code: ErrorCode,
        detail: String,
        /// The volume in use, for [`ErrorCode::Busy`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        volume: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Not a whole disk of this machine, or a write to a system disk.
    NotAllowed,
    /// Misaligned, too long or malformed request.
    BadRequest,
    /// macOS refused raw access: the helper's executable (Anubis) lacks
    /// Full Disk Access. Administrator rights alone are not enough there.
    DiskAccess,
    /// A volume of the disk is in use: nothing was written.
    Busy,
    /// The operating system refused or failed the operation.
    Io,
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        let bytes = [0u8, 1, 0x7f, 0x80, 0xff];
        assert_eq!(to_hex(&bytes), "00017f80ff");
        assert_eq!(from_hex("00017f80ff").unwrap(), bytes);
        assert_eq!(from_hex("0"), None);
        assert_eq!(from_hex("zz"), None);
    }

    #[test]
    fn messages_have_a_stable_shape() {
        let req = Request::Read {
            path: "/dev/sdb".into(),
            offset: 4096,
            len: 4096,
        };
        assert_eq!(
            serde_json::to_string(&req).unwrap(),
            r#"{"op":"read","path":"/dev/sdb","offset":4096,"len":4096}"#
        );
        let resp = Response::Error {
            code: ErrorCode::NotAllowed,
            detail: "system disk".into(),
            volume: None,
        };
        assert_eq!(
            serde_json::to_string(&resp).unwrap(),
            r#"{"status":"error","code":"not_allowed","detail":"system disk"}"#
        );
        assert_eq!(
            serde_json::to_string(&Request::Release {
                path: "/dev/sdb".into()
            })
            .unwrap(),
            r#"{"op":"release","path":"/dev/sdb"}"#
        );
        let progress = Response::Progress {
            event: CheckEvent::Verified {
                index: 7,
                ok: true,
                io_error: false,
            },
        };
        let json = r#"{"status":"progress","event":{"kind":"verified","index":7,"ok":true,"io_error":false}}"#;
        assert_eq!(serde_json::to_string(&progress).unwrap(), json);
        assert_eq!(serde_json::from_str::<Response>(json).unwrap(), progress);
    }
}
