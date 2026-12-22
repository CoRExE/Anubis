use anubis_i18n::t;
use anyhow::{Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_NO_BUFFERING, FILE_FLAG_WRITE_THROUGH};
use windows_sys::Win32::System::Ioctl::{FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME};

use super::{AlignedBuffer, BlockDevice};

pub struct DeviceImpl {
    file: File,
    /// Volumes of the disk, locked for as long as the device is open.
    /// Closing these handles unlocks them; Windows remounts them on next access.
    _locked_volumes: Vec<File>,
}

/// Sends a control code that takes no input and returns no output.
fn control(file: &File, code: u32) -> std::io::Result<()> {
    let mut bytes_returned = 0;
    let ok = unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            file.as_raw_handle() as _,
            code,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Locks and dismounts a volume (`\\.\E:` or `\\?\Volume{…}`), returning the
/// handle that holds the lock.
fn lock_volume(path: &str) -> Result<File> {
    let volume = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .with_context(|| t!("legit.io.windows_open_failed", path = path))?;
    control(&volume, FSCTL_LOCK_VOLUME)
        .and_then(|()| control(&volume, FSCTL_DISMOUNT_VOLUME))
        .map_err(|e| super::VolumeBusy {
            volume: path.trim_start_matches(r"\\.\").to_string(),
            message: t!("legit.io.windows_lock_failed", path = path, error = e),
        })?;
    Ok(volume)
}

fn open_raw(path: &str) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    // FILE_FLAG_NO_BUFFERING disables filesystem caching
    // FILE_FLAG_WRITE_THROUGH forces direct disk writes
    options.custom_flags(FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH);
    options
        .open(path)
        .with_context(|| t!("legit.io.windows_open_failed", path = path))
}

fn device(file: File, locked_volumes: Vec<File>) -> BlockDevice {
    BlockDevice {
        inner: DeviceImpl {
            file,
            _locked_volumes: locked_volumes,
        },
        // On Windows, FILE_FLAG_NO_BUFFERING requires sector-aligned access.
        sector_size: 4096,
    }
}

impl DeviceImpl {
    pub fn open_disk(disk: &anubis_disk::Disk) -> Result<BlockDevice> {
        let mut locked = Vec::new();
        for p in &disk.partitions {
            let is_volume = p.path.starts_with(r"\\.\") || p.path.starts_with(r"\\?\Volume");
            if is_volume && (p.filesystem.is_some() || !p.mount_points.is_empty()) {
                locked.push(lock_volume(&p.path)?);
            }
        }
        Ok(device(open_raw(&disk.path)?, locked))
    }

    /// Opens a path typed by hand: a volume (`\\.\E:`) is locked and
    /// dismounted on a best-effort basis, as it is the handle itself.
    pub fn open(path: &str) -> Result<BlockDevice> {
        let file = open_raw(path)?;
        let _ = control(&file, FSCTL_LOCK_VOLUME);
        let _ = control(&file, FSCTL_DISMOUNT_VOLUME);
        Ok(device(file, Vec::new()))
    }

    pub fn read_sector(&mut self, offset: u64, buffer: &mut AlignedBuffer) -> Result<()> {
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.read_exact(buffer.as_mut_slice())?;
        Ok(())
    }

    pub fn write_sector(&mut self, offset: u64, buffer: &AlignedBuffer) -> Result<()> {
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.write_all(buffer.as_slice())?;
        Ok(())
    }

    pub fn size(&self) -> Result<u64> {
        // On Windows, querying metadata on a physical drive returns ERROR_INVALID_FUNCTION.
        // We do not propagate the error, fallback to files only.
        if let Ok(meta) = self.file.metadata() {
            if meta.is_file() {
                return Ok(meta.len());
            }
        }

        let mut length: i64 = 0;
        let mut bytes_returned: u32 = 0;

        unsafe {
            let res = windows_sys::Win32::System::IO::DeviceIoControl(
                self.file.as_raw_handle() as _,
                windows_sys::Win32::System::Ioctl::IOCTL_DISK_GET_LENGTH_INFO,
                std::ptr::null(),
                0,
                &mut length as *mut _ as *mut _,
                std::mem::size_of::<i64>() as u32,
                &mut bytes_returned,
                std::ptr::null_mut(),
            );

            if res != 0 {
                Ok(length as u64)
            } else {
                let err = std::io::Error::last_os_error();
                anyhow::bail!("{}", t!("legit.io.windows_size_failed", error = err));
            }
        }
    }
}
