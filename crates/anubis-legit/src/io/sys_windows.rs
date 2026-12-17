use anubis_i18n::t;
use anyhow::{Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::windows::fs::OpenOptionsExt;
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_NO_BUFFERING, FILE_FLAG_WRITE_THROUGH};

use super::{AlignedBuffer, BlockDevice};

pub struct DeviceImpl {
    file: File,
}

impl DeviceImpl {
    pub fn open(path: &str) -> Result<BlockDevice> {
        let mut options = OpenOptions::new();
        options.read(true).write(true);

        // FILE_FLAG_NO_BUFFERING disables filesystem caching
        // FILE_FLAG_WRITE_THROUGH forces direct disk writes
        options.custom_flags(FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH);

        let file = options
            .open(path)
            .with_context(|| t!("legit.io.windows_open_failed", path = path))?;

        use std::os::windows::io::AsRawHandle;
        let handle = file.as_raw_handle() as isize;
        let mut bytes_returned = 0;

        unsafe {
            // FSCTL_LOCK_VOLUME: Locks the volume to prevent filesystem interference
            let fsctl_lock_volume = 0x90018;
            windows_sys::Win32::System::IO::DeviceIoControl(
                handle as _,
                fsctl_lock_volume,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                0,
                &mut bytes_returned,
                std::ptr::null_mut(),
            );

            // FSCTL_DISMOUNT_VOLUME: Dismounts the volume (strongly recommended before raw writes)
            let fsctl_dismount_volume = 0x90020;
            windows_sys::Win32::System::IO::DeviceIoControl(
                handle as _,
                fsctl_dismount_volume,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                0,
                &mut bytes_returned,
                std::ptr::null_mut(),
            );
        }

        let device = Self { file };

        // On Windows, FILE_FLAG_NO_BUFFERING requires sector-aligned access.
        let sector_size = 4096;

        Ok(BlockDevice {
            inner: device,
            sector_size,
        })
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

        use std::os::windows::io::AsRawHandle;
        let handle = self.file.as_raw_handle() as isize;

        let mut length: i64 = 0;
        let mut bytes_returned: u32 = 0;

        unsafe {
            let res = windows_sys::Win32::System::IO::DeviceIoControl(
                handle as _,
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
