use anyhow::{Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};

#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt;

#[cfg(target_os = "macos")]
use std::os::fd::AsRawFd;

use super::{AlignedBuffer, BlockDevice};

pub struct DeviceImpl {
    file: File,
}

impl DeviceImpl {
    pub fn open(path: &str) -> Result<BlockDevice> {
        let mut options = OpenOptions::new();
        options.read(true).write(true);

        #[cfg(target_os = "linux")]
        {
            // O_DIRECT disables page cache, O_SYNC ensures physical write completion
            options.custom_flags(libc::O_DIRECT | libc::O_SYNC);
        }

        let file = match options.open(path) {
            Ok(f) => f,
            Err(e) if e.raw_os_error() == Some(16) => {
                // EBUSY = 16 (Resource busy)
                #[cfg(target_os = "macos")]
                {
                    tracing::warn!("{}", crate::i18n::Msg::MacosUnmountWarn.get());
                    // diskutil uses /dev/diskX, not /dev/rdiskX
                    let base_path = path.replace("rdisk", "disk");
                    let status = std::process::Command::new("diskutil")
                        .args(&["unmountDisk", &base_path])
                        .status()
                        .context("Failed to execute diskutil command")?;

                    if status.success() {
                        tracing::info!("{}", crate::i18n::Msg::MacosUnmountSuccess.get());
                        options
                            .open(path)
                            .with_context(|| crate::i18n::macos_unmount_error_open(path))?
                    } else {
                        return Err(e)
                            .context(crate::i18n::macos_unmount_error_dismount(&base_path));
                    }
                }
                #[cfg(not(target_os = "macos"))]
                {
                    return Err(e).context(crate::i18n::Msg::UnixLockBusy.get());
                }
            }
            Err(e) => return Err(e).with_context(|| crate::i18n::unix_open_error_sudo(path)),
        };

        #[cfg(target_os = "macos")]
        {
            let fd = file.as_raw_fd();
            // On macOS, F_NOCACHE is used to disable OS caching
            let res = unsafe { libc::fcntl(fd, libc::F_NOCACHE, 1) };
            if res == -1 {
                return Err(std::io::Error::last_os_error())
                    .context(crate::i18n::Msg::MacosFNoCacheError.get());
            }
        }

        let device = Self { file };

        let sector_size = 4096; // Default to 4K sector size for modern Direct I/O compatibility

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
        let meta = self.file.metadata()?;
        if meta.is_file() {
            return Ok(meta.len());
        }

        #[cfg(target_os = "macos")]
        {
            use std::os::fd::AsRawFd;
            let fd = self.file.as_raw_fd();
            let mut block_size: u32 = 0;
            let mut block_count: u64 = 0;
            // DKIOCGETBLOCKSIZE = 0x40046418
            // DKIOCGETBLOCKCOUNT = 0x40086419
            let res_size = unsafe { libc::ioctl(fd, 0x40046418, &mut block_size) };
            let res_count = unsafe { libc::ioctl(fd, 0x40086419, &mut block_count) };
            if res_size == 0 && res_count == 0 {
                return Ok(block_count * (block_size as u64));
            }
        }

        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            let fd = self.file.as_raw_fd();
            let mut size: u64 = 0;
            // BLKGETSIZE64. The ioctl request type is c_ulong on glibc and c_int on
            // musl: `as _` keeps the same bit pattern for both.
            const BLKGETSIZE64: u32 = 0x8008_1272;
            let res = unsafe { libc::ioctl(fd, BLKGETSIZE64 as _, &mut size) };
            if res == 0 {
                return Ok(size);
            }
        }

        let mut cloned = self.file.try_clone()?;
        let size = cloned.seek(SeekFrom::End(0))?;
        Ok(size)
    }
}
