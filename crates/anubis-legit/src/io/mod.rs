use anubis_i18n::t;
use anyhow::Result;
use std::alloc::{Layout, alloc, dealloc};
use std::ptr::NonNull;

#[cfg(unix)]
mod sys_unix;
#[cfg(unix)]
mod unmount;
#[cfg(unix)]
use sys_unix::DeviceImpl;

#[cfg(windows)]
mod sys_windows;
#[cfg(windows)]
use sys_windows::DeviceImpl;

/// An aligned memory buffer, required for Direct I/O operations.
pub struct AlignedBuffer {
    ptr: NonNull<u8>,
    layout: Layout,
}

impl AlignedBuffer {
    pub fn new(size: usize, align: usize) -> Self {
        assert!(align.is_power_of_two(), "Alignment must be a power of two");
        let layout = Layout::from_size_align(size, align).expect("Invalid layout");
        let ptr = unsafe { alloc(layout) };
        let ptr = NonNull::new(ptr).expect("Memory allocation failed for AlignedBuffer");

        // Initialize to zero for safety
        unsafe {
            std::ptr::write_bytes(ptr.as_ptr(), 0, layout.size());
        }

        Self { ptr, layout }
    }

    pub fn as_slice(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.layout.size()) }
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.layout.size()) }
    }
}

impl Drop for AlignedBuffer {
    fn drop(&mut self) {
        unsafe {
            dealloc(self.ptr.as_ptr(), self.layout);
        }
    }
}

unsafe impl Send for AlignedBuffer {}
unsafe impl Sync for AlignedBuffer {}

/// A volume of the disk is in use: it could not be unmounted (or locked, on
/// Windows), and nothing was written.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct VolumeBusy {
    /// What the user knows the volume by: its mount point, or its path.
    pub volume: String,
    message: String,
}

/// Represents a physical block device.
pub struct BlockDevice {
    inner: DeviceImpl,
    pub sector_size: usize,
}

impl BlockDevice {
    /// Opens the device exclusively and disables OS caching.
    pub fn open(path: &str) -> Result<Self> {
        DeviceImpl::open(path)
    }

    /// Opens a whole disk from the device list, refusing a system disk.
    ///
    /// Every mounted volume of the disk is unmounted first, and mounted back
    /// when the device is dropped: writing under a mounted filesystem
    /// corrupts it. A volume in use stops the opening with a message that
    /// names it. On Windows the volumes are locked and dismounted, and
    /// Windows mounts them again on next access.
    pub fn open_disk(disk: &anubis_disk::Disk) -> Result<Self> {
        if disk.system {
            anyhow::bail!("{}", t!("legit.io.system_disk", path = disk.path));
        }
        DeviceImpl::open_disk(disk)
    }

    /// Reads a sector into the aligned buffer.
    pub fn read_sector(&mut self, offset: u64, buffer: &mut AlignedBuffer) -> Result<()> {
        if buffer.as_slice().len() % self.sector_size != 0 {
            anyhow::bail!("{}", t!("legit.io.sector_multiple"));
        }
        self.inner.read_sector(offset, buffer)
    }

    /// Writes the aligned buffer content to the sector.
    pub fn write_sector(&mut self, offset: u64, buffer: &AlignedBuffer) -> Result<()> {
        if buffer.as_slice().len() % self.sector_size != 0 {
            anyhow::bail!("{}", t!("legit.io.sector_multiple"));
        }
        self.inner.write_sector(offset, buffer)
    }

    /// Returns the total size of the device in bytes.
    pub fn size(&self) -> Result<u64> {
        self.inner.size()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    #[test]
    fn test_aligned_buffer() {
        let mut buf = AlignedBuffer::new(4096, 4096);
        assert_eq!(buf.as_slice().len(), 4096);
        assert_eq!((buf.as_slice().as_ptr() as usize) % 4096, 0);

        buf.as_mut_slice()[0] = 42;
        assert_eq!(buf.as_slice()[0], 42);
    }

    #[test]
    fn test_block_device_read_write() {
        // Warning: Direct I/O on regular files might fail depending on the filesystem (e.g. tmpfs)
        // So we only run this test on Windows or ignore errors related to O_DIRECT not supported
        let temp_file = NamedTempFile::new().unwrap();
        let path = temp_file.path().to_str().unwrap();

        // Write some dummy data first
        std::fs::write(path, vec![0u8; 8192]).unwrap();

        match BlockDevice::open(path) {
            Ok(mut device) => {
                let mut buf = AlignedBuffer::new(4096, 4096);
                buf.as_mut_slice()[0] = 99;

                // Write aligned
                device.write_sector(0, &buf).unwrap();

                // Read aligned
                let mut read_buf = AlignedBuffer::new(4096, 4096);
                device.read_sector(0, &mut read_buf).unwrap();

                assert_eq!(read_buf.as_slice()[0], 99);
            }
            Err(e) => {
                println!("Skipping Direct I/O test due to fs/OS limitations: {e}");
            }
        }
    }
}
