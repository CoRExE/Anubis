use anubis_i18n::t;

#[derive(Clone, Debug)]
pub struct DriveInfo {
    pub display_name: String,
    pub path: String,
    pub size_bytes: u64,
    /// Model / volume name as reported by the OS.
    pub model: String,
    /// Removable or external device (USB key, external drive...).
    pub removable: bool,
    /// Hosts the running OS or the running executable: destructive actions must refuse it.
    pub system: bool,
}

impl std::fmt::Display for DriveInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.display_name)
    }
}

#[cfg(target_os = "windows")]
fn list_platform_drives() -> Vec<DriveInfo> {
    use std::process::Command;
    let mut drives = Vec::new();

    // On Windows, we must target logical volumes (e.g. \\.\D:) instead of physical drives
    // to obtain OS lock authorization (FSCTL_LOCK_VOLUME) and perform raw writes.
    let output = Command::new("powershell")
        .args([
            "-NoProfile", 
            "-Command", 
            "Get-CimInstance Win32_LogicalDisk | Select-Object DeviceID, VolumeName, Size, DriveType | ConvertTo-Csv -NoTypeInformation"
        ])
        .output();

    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        // CSV Format: "DeviceID","VolumeName","Size","DriveType"
        // "C:","Windows","1024000000","3"
        for line in stdout.lines().skip(1) {
            // Skip header
            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            // Clean surrounding quotes
            let parts: Vec<String> = line
                .split(',')
                .map(|s| s.trim_matches('"').to_string())
                .collect();

            if parts.len() >= 4 {
                let device_id = &parts[0]; // e.g., "C:"
                let volume_name = &parts[1];
                let size_str = &parts[2];
                let drive_type = &parts[3];

                let size_bytes: u64 = size_str.parse().unwrap_or(0);
                if size_bytes == 0 {
                    continue;
                } // Ignore empty drives (e.g., optical drives with no media)

                let size_gb = size_bytes as f64 / 1_000_000_000.0;
                let path = format!("\\\\.\\{device_id}");

                let location = if drive_type == "2" {
                    t!("legit.drives.location.usb")
                } else {
                    t!("legit.drives.location.internal")
                };
                let display_name = if volume_name.is_empty() {
                    t!(
                        "legit.drives.name.windows",
                        location = location,
                        device_id = device_id,
                        size_gb = format!("{size_gb:.1}"),
                        path = path
                    )
                } else {
                    t!(
                        "legit.drives.name.windows_volume",
                        location = location,
                        device_id = device_id,
                        volume_name = volume_name,
                        size_gb = format!("{size_gb:.1}"),
                        path = path
                    )
                };

                drives.push(DriveInfo {
                    display_name,
                    path,
                    size_bytes,
                    model: if volume_name.is_empty() {
                        device_id.clone()
                    } else {
                        volume_name.clone()
                    },
                    removable: drive_type == "2",
                    system: false,
                });
            }
        }
    }

    if drives.is_empty() {
        for letter in b'D'..=b'Z' {
            let path = format!("\\\\.\\{}:", letter as char);
            if std::fs::File::open(&path).is_ok() {
                drives.push(DriveInfo {
                    display_name: t!(
                        "legit.drives.name.letter",
                        letter = letter as char,
                        path = path
                    ),
                    path: path.clone(),
                    size_bytes: 0,
                    model: format!("{}:", letter as char),
                    removable: false,
                    system: false,
                });
            }
        }
    }
    drives
}

#[cfg(target_os = "linux")]
fn list_platform_drives() -> Vec<DriveInfo> {
    use std::process::Command;
    let mut drives = Vec::new();

    // Use -b for bytes output, -n to omit headers
    let output = Command::new("lsblk")
        .args(["-b", "-d", "-n", "-o", "NAME,MODEL,SIZE,RM"])
        .output();

    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            let mut parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                let rm = parts.pop().unwrap_or("0");
                let size_str = parts.pop().unwrap_or("0");
                let size_bytes: u64 = size_str.parse().unwrap_or(0);
                let size_gb = size_bytes as f64 / 1_000_000_000.0;
                let name = if parts.len() > 1 {
                    parts[1..].join(" ")
                } else {
                    t!("legit.drives.unknown").to_string()
                };
                let path = format!("/dev/{}", parts[0]);

                let location = if rm == "1" {
                    t!("legit.drives.location.removable")
                } else {
                    t!("legit.drives.location.internal")
                };
                drives.push(DriveInfo {
                    display_name: t!(
                        "legit.drives.name",
                        location = location,
                        name = name,
                        size_gb = format!("{size_gb:.1}"),
                        path = path
                    ),
                    path,
                    size_bytes,
                    model: name,
                    removable: rm == "1",
                    system: false,
                });
            }
        }
    }

    drives
}

#[cfg(target_os = "macos")]
fn list_platform_drives() -> Vec<DriveInfo> {
    use std::process::Command;
    let mut drives = Vec::new();

    let output = Command::new("diskutil").arg("list").output();
    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            // Synthesized disks are APFS containers living on a physical disk
            // already listed; disk images are not real devices.
            if line.starts_with("/dev/disk")
                && !line.contains("synthesized")
                && !line.contains("disk image")
            {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if let Some(path) = parts.first() {
                    let info_output = Command::new("diskutil").args(["info", path]).output();
                    if let Ok(info_out) = info_output {
                        let info_str = String::from_utf8_lossy(&info_out.stdout);
                        let mut name = t!("legit.drives.unknown").to_string();
                        let mut size_bytes: u64 = 0;
                        let mut is_external = false;

                        for info_line in info_str.lines() {
                            if info_line.contains("Device / Media Name:") {
                                name = info_line.split(':').nth(1).unwrap_or("").trim().to_string();
                            }
                            if info_line.contains("Disk Size:") {
                                // "Disk Size:                 128.0 GB (128035676160 Bytes) ..."
                                if let Some(bytes_str) = info_line.split('(').nth(1) {
                                    if let Some(num_str) = bytes_str.split(" Bytes").next() {
                                        size_bytes = num_str.parse().unwrap_or(0);
                                    }
                                }
                            }
                            if info_line.contains("Device Location:")
                                && info_line.contains("External")
                            {
                                is_external = true;
                            }
                        }

                        // diskutil uses /dev/diskX paths rather than /dev/rdiskX
                        let rdisk_path = path.replace("/dev/disk", "/dev/rdisk");
                        let location = if is_external {
                            t!("legit.drives.location.external")
                        } else {
                            t!("legit.drives.location.internal")
                        };
                        let size_gb = size_bytes as f64 / 1_000_000_000.0;

                        drives.push(DriveInfo {
                            display_name: t!(
                                "legit.drives.name",
                                location = location,
                                name = name,
                                size_gb = format!("{size_gb:.1}"),
                                path = rdisk_path
                            ),
                            path: rdisk_path,
                            size_bytes,
                            model: name,
                            removable: is_external,
                            system: false,
                        });
                    }
                }
            }
        }
    }

    drives
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn list_platform_drives() -> Vec<DriveInfo> {
    vec![]
}

/// Lists the physical drives, flagging the ones that host the OS or the
/// running executable (`system: true`).
pub fn list_physical_drives() -> Vec<DriveInfo> {
    let protected = protected_disks();
    let mut drives = list_platform_drives();
    for d in drives.iter_mut() {
        d.system = protected.iter().any(|p| p == &d.path);
    }
    drives
}

/// Paths (in the same format as `DriveInfo::path`) of the physical disks that
/// must never be wiped: the one holding the OS root and the one holding the
/// running executable.
pub fn protected_disks() -> Vec<String> {
    let mut targets: Vec<std::path::PathBuf> = Vec::new();
    #[cfg(windows)]
    targets.push(std::path::PathBuf::from(format!(
        "{}\\",
        std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())
    )));
    #[cfg(not(windows))]
    targets.push(std::path::PathBuf::from("/"));
    if let Ok(exe) = std::env::current_exe() {
        targets.push(exe);
    }

    let mut out: Vec<String> = Vec::new();
    for t in targets {
        if let Some(disk) = physical_disk_for(&t) {
            if !out.contains(&disk) {
                out.push(disk);
            }
        }
    }
    out
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(target_os = "macos")]
fn physical_disk_for(path: &std::path::Path) -> Option<String> {
    // df gives the mounted device, e.g. /dev/disk3s1s1
    let df = run("df", &["-P", path.to_str()?])?;
    let dev = df.lines().nth(1)?.split_whitespace().next()?.to_string();

    let field = |info: &str, key: &str| -> Option<String> {
        info.lines()
            .find(|l| l.trim_start().starts_with(key))
            .and_then(|l| l.split(':').nth(1))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };

    let info = run("diskutil", &["info", &dev])?;
    // APFS volumes live in a synthesized container: follow it to its physical store.
    let whole = match field(&info, "APFS Physical Store:") {
        Some(store) => field(&run("diskutil", &["info", &store])?, "Part of Whole:")?,
        None => field(&info, "Part of Whole:")?,
    };
    Some(format!("/dev/r{whole}"))
}

#[cfg(target_os = "linux")]
fn physical_disk_for(path: &std::path::Path) -> Option<String> {
    let src = run(
        "findmnt",
        &["-n", "-o", "SOURCE", "--target", path.to_str()?],
    )?;
    // btrfs reports "/dev/sda2[/@]": drop the subvolume part
    let mut src = src.trim().split('[').next()?.to_string();
    // Some systems (cloud images, kernels booted without an initramfs) mount the
    // root as "/dev/root", which is not a real node: resolve the mounted device
    // from its major:minor number through sysfs instead.
    if !std::path::Path::new(&src).exists() {
        let majmin = run(
            "findmnt",
            &["-n", "-o", "MAJ:MIN", "--target", path.to_str()?],
        )?;
        let sys = std::fs::canonicalize(format!("/sys/dev/block/{}", majmin.trim())).ok()?;
        src = format!("/dev/{}", sys.file_name()?.to_str()?);
    }
    // Inverse dependency tree: walks up LVM / LUKS layers to the physical disk.
    let tree = run("lsblk", &["-n", "-s", "-o", "NAME,TYPE", &src])?;
    let name = tree.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let name = it.next()?;
        (it.next()? == "disk").then(|| {
            name.trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
                .to_string()
        })
    })?;
    Some(format!("/dev/{name}"))
}

#[cfg(target_os = "windows")]
fn physical_disk_for(path: &std::path::Path) -> Option<String> {
    // DriveInfo paths are logical volumes (\\.\C:) on Windows.
    // TODO: map volumes to their physical disk (IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS)
    // so that sibling partitions of the system disk are protected too.
    let s = path.to_str()?;
    let letter = s.chars().next().filter(|c| c.is_ascii_alphabetic())?;
    Some(format!("\\\\.\\{}:", letter.to_ascii_uppercase()))
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn physical_disk_for(_path: &std::path::Path) -> Option<String> {
    None
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests {
    use super::*;

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn root_disk_is_protected() {
        let protected = protected_disks();
        assert!(!protected.is_empty(), "the disk hosting / must be detected");
        assert!(protected.iter().all(|p| p.starts_with("/dev/")));
    }
}
