//! anubis-disk — one description of storage devices on macOS, Linux and Windows.
//!
//! [`list_disks`] returns every whole disk with its partitions, the volumes
//! they hold (APFS volumes, LUKS or LVM layers) and their mount points. Disks
//! that host the running OS or the running executable are flagged
//! [`Disk::system`]: destructive actions must refuse them.
//!
//! Each platform reads the structured output of a system tool (`diskutil
//! -plist`, `lsblk -J`, PowerShell storage cmdlets as JSON). The parsers are
//! compiled on every platform so that their tests run everywhere.

use serde::Serialize;
use serde_json::Value;

#[cfg(any(test, target_os = "linux"))]
mod linux;
#[cfg(any(test, target_os = "macos"))]
mod macos;
#[cfg(any(test, target_os = "windows"))]
mod windows;

/// How a disk is attached to the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Bus {
    Usb,
    Sata,
    Ata,
    Nvme,
    /// PCI Express storage that is not reported as NVMe (Thunderbolt enclosures on macOS).
    Pcie,
    /// SCSI, SAS and similar.
    Scsi,
    /// SD and MMC cards.
    Sd,
    Thunderbolt,
    /// Apple silicon internal storage.
    Fabric,
    /// Virtual machine disks (virtio, Xen, Hyper-V, VHD).
    Virtual,
    Unknown,
}

/// A whole physical disk.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Disk {
    /// Short identifier: `disk4`, `sdb`, `PhysicalDrive1`.
    pub id: String,
    /// Path to open for raw access: `/dev/rdisk4`, `/dev/sdb`, `\\.\PhysicalDrive1`.
    pub path: String,
    /// Model as reported by the OS, empty when unknown.
    pub model: String,
    pub size_bytes: u64,
    pub bus: Bus,
    /// Removable media or external device (USB key, card, external drive).
    pub removable: bool,
    /// Hosts the running OS or the running executable: destructive actions must refuse it.
    pub system: bool,
    /// Partitions in on-disk order. A disk formatted without a partition
    /// table shows one partition with the disk's own id and path.
    pub partitions: Vec<Partition>,
}

/// A partition of a [`Disk`].
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Partition {
    /// `disk4s1`, `sdb1`, `D:`.
    pub id: String,
    /// `/dev/disk4s1`, `/dev/sdb1`, `\\.\D:`.
    pub path: String,
    pub size_bytes: u64,
    /// Normalized filesystem type (see [`normalize_fs`]), `None` when unknown or unformatted.
    pub filesystem: Option<String>,
    pub label: Option<String>,
    pub mount_points: Vec<String>,
    /// Space the mounted filesystems report as free, `None` when nothing is mounted.
    pub free_bytes: Option<u64>,
    /// Volumes stacked on the partition: APFS volumes, LUKS or LVM layers.
    pub volumes: Vec<Volume>,
}

/// A volume living inside a [`Partition`].
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    pub id: String,
    pub path: String,
    pub filesystem: Option<String>,
    pub label: Option<String>,
    pub mount_points: Vec<String>,
}

impl Disk {
    /// Every mount point on the disk, partitions and volumes included.
    pub fn mount_points(&self) -> impl Iterator<Item = &str> {
        self.partitions.iter().flat_map(|p| {
            p.mount_points
                .iter()
                .chain(p.volumes.iter().flat_map(|v| v.mount_points.iter()))
                .map(String::as_str)
        })
    }

    /// The names the user knows the disk by: the labels of its volumes, as
    /// Finder or Explorer show them, without the OS's service volumes (EFI,
    /// recovery…). Empty when nothing is labelled.
    pub fn volume_names(&self) -> Vec<&str> {
        self.partitions
            .iter()
            .flat_map(|p| {
                std::iter::once((&p.label, &p.mount_points))
                    .chain(p.volumes.iter().map(|v| (&v.label, &v.mount_points)))
            })
            .filter(|(_, mounts)| !mounts.iter().any(|m| m.starts_with("/System/Volumes/")))
            .filter_map(|(label, _)| label.as_deref())
            .filter(|label| !is_service_label(label))
            .collect()
    }

    /// Filesystem of the largest partition that has one.
    pub fn main_filesystem(&self) -> Option<&str> {
        self.partitions
            .iter()
            .filter(|p| p.filesystem.is_some())
            .max_by_key(|p| p.size_bytes)
            .and_then(|p| p.filesystem.as_deref())
    }

    /// Total size and free space of the partitions whose free space is known,
    /// `None` when no filesystem of the disk is mounted.
    pub fn measured_space(&self) -> Option<(u64, u64)> {
        self.partitions
            .iter()
            .filter_map(|p| Some((p.size_bytes, p.free_bytes?.min(p.size_bytes))))
            .reduce(|a, b| (a.0 + b.0, a.1 + b.1))
    }
}

/// Labels of the volumes an OS creates for itself and hides from the user.
fn is_service_label(label: &str) -> bool {
    const SERVICE: [&str; 13] = [
        "efi",
        "esp",
        "system reserved",
        "réservé au système",
        "recovery",
        "récupération",
        "winre",
        "preboot",
        "update",
        "vm",
        "xart",
        "hardware",
        "iscpreboot",
    ];
    SERVICE.contains(&label.trim().to_lowercase().as_str())
}

/// Lists the whole disks of the machine, with the system disks flagged.
///
/// Returns an empty list when the platform tool is missing or fails.
pub fn list_disks() -> Vec<Disk> {
    let mut disks = platform_disks();
    #[cfg(unix)]
    measure_free_space(&mut disks);
    mark_system(&mut disks, &protected_targets());
    disks
}

#[cfg(target_os = "macos")]
fn platform_disks() -> Vec<Disk> {
    macos::list()
}

#[cfg(target_os = "linux")]
fn platform_disks() -> Vec<Disk> {
    linux::list()
}

#[cfg(target_os = "windows")]
fn platform_disks() -> Vec<Disk> {
    windows::list()
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn platform_disks() -> Vec<Disk> {
    Vec::new()
}

/// Asks each mounted filesystem for its free space (Windows reports it with the volumes).
#[cfg(unix)]
fn measure_free_space(disks: &mut [Disk]) {
    for p in disks.iter_mut().flat_map(|d| &mut d.partitions) {
        let mut free = std::iter::once(&p.mount_points)
            .chain(p.volumes.iter().map(|v| &v.mount_points))
            .filter_map(|mounts| mounts.iter().find_map(|m| free_space(m)));
        p.free_bytes = if p.filesystem.as_deref() == Some("apfs") {
            // APFS volumes share the free space of their container.
            free.next()
        } else {
            free.reduce(|a, b| a + b)
        };
    }
}

/// Free space available to the user on a mounted filesystem.
#[cfg(unix)]
fn free_space(mount: &str) -> Option<u64> {
    let path = std::ffi::CString::new(mount).ok()?;
    // macOS: `statvfs` counts blocks on 32 bits, `statfs` on 64.
    #[cfg(target_os = "macos")]
    {
        let mut fs: libc::statfs = unsafe { std::mem::zeroed() };
        let ok = unsafe { libc::statfs(path.as_ptr(), &mut fs) } == 0;
        ok.then(|| fs.f_bavail * u64::from(fs.f_bsize))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut fs: libc::statvfs = unsafe { std::mem::zeroed() };
        let ok = unsafe { libc::statvfs(path.as_ptr(), &mut fs) } == 0;
        #[allow(clippy::unnecessary_cast)] // the types vary with the target
        ok.then(|| fs.f_bavail as u64 * fs.f_frsize as u64)
    }
}

/// Paths whose disk must never be wiped: the OS root and the running executable.
fn protected_targets() -> Vec<String> {
    let mut targets = Vec::new();
    if cfg!(windows) {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        targets.push(format!("{drive}\\"));
    } else {
        targets.push("/".to_string());
    }
    if let Some(exe) = std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::canonicalize(p).ok())
    {
        let exe = exe.to_string_lossy();
        // Windows canonical paths carry the \\?\ verbatim prefix.
        targets.push(exe.trim_start_matches(r"\\?\").to_string());
    }
    targets
}

/// Flags the disk holding each target: the one with the longest mount point
/// containing it.
fn mark_system(disks: &mut [Disk], targets: &[String]) {
    for target in targets {
        let best = disks
            .iter()
            .enumerate()
            .flat_map(|(i, d)| d.mount_points().map(move |m| (i, m)))
            .filter(|(_, m)| mount_contains(m, target))
            .max_by_key(|(_, m)| normalize_path(m).len())
            .map(|(i, _)| i);
        if let Some(i) = best {
            disks[i].system = true;
        }
    }
}

/// Lowercase for Windows drive paths, `/` separators, no trailing separator.
fn normalize_path(path: &str) -> String {
    let mut p = path.replace('\\', "/");
    if p.as_bytes().get(1) == Some(&b':') {
        p = p.to_lowercase();
    }
    while p.len() > 1 && p.ends_with('/') {
        p.pop();
    }
    p
}

/// Whether `path` is `mount` or lies under it, compared component by component.
fn mount_contains(mount: &str, path: &str) -> bool {
    let (mount, path) = (normalize_path(mount), normalize_path(path));
    mount == "/" || path == mount || path.starts_with(&format!("{mount}/"))
}

/// Normalizes the filesystem names of the three platforms to one vocabulary:
/// `fat`, `exfat`, `ntfs`, `apfs`, `hfs`, `ext4`… (other names are kept, lowercased).
pub fn normalize_fs(name: &str) -> Option<String> {
    let lower = name.trim().to_lowercase();
    let fs = match lower.as_str() {
        "" => return None,
        "msdos" | "vfat" | "fat" | "fat12" | "fat16" | "fat32" => "fat",
        "ntfs3" | "ufsd_ntfs" | "tuxera_ntfs" => "ntfs",
        "hfs+" | "hfsx" => "hfs",
        "crypto_luks" => "luks",
        "lvm2_member" => "lvm",
        other => other,
    };
    Some(fs.to_string())
}

/// Runs a command and returns its standard output when it succeeds.
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

// --- Lenient readers for JSON whose types vary between tool versions. ---

/// A string field, `None` when absent, null or blank.
fn str_field(v: &Value, key: &str) -> Option<String> {
    match v.get(key)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A number field that some versions print as a string.
fn u64_field(v: &Value, key: &str) -> u64 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

#[cfg(any(test, target_os = "macos", target_os = "linux"))]
/// A boolean field that some versions print as `"1"` / `"0"` or `1` / `0`.
fn bool_field(v: &Value, key: &str) -> bool {
    match v.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_u64() == Some(1),
        Some(Value::String(s)) => matches!(s.trim(), "1" | "true" | "True"),
        _ => false,
    }
}

/// An array field; a lone object counts as a one-element array.
fn list_field<'a>(v: &'a Value, key: &str) -> Vec<&'a Value> {
    match v.get(key) {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(o @ Value::Object(_)) => vec![o],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(id: &str, mounts: &[&str]) -> Disk {
        Disk {
            id: id.into(),
            path: id.into(),
            model: String::new(),
            size_bytes: 1,
            bus: Bus::Unknown,
            removable: false,
            system: false,
            partitions: vec![Partition {
                mount_points: mounts.iter().map(|m| m.to_string()).collect(),
                ..Default::default()
            }],
        }
    }

    #[test]
    fn mount_matching_is_by_component() {
        assert!(mount_contains("/", "/usr/bin"));
        assert!(mount_contains("/Volumes/USB", "/Volumes/USB/app"));
        assert!(mount_contains("/Volumes/USB", "/Volumes/USB"));
        assert!(!mount_contains("/Volumes/USB", "/Volumes/USB2/app"));
        assert!(mount_contains(r"C:\", r"c:\Windows\explorer.exe"));
        assert!(mount_contains(r"D:\mnt\data\", r"D:\mnt\data\x"));
        assert!(!mount_contains(r"D:\", r"C:\Windows"));
    }

    #[test]
    fn the_longest_mount_point_wins() {
        let mut disks = vec![disk("a", &["/"]), disk("b", &["/Volumes/USB"])];
        mark_system(&mut disks, &["/Volumes/USB/Anubis.app".into()]);
        assert!(!disks[0].system);
        assert!(disks[1].system);

        mark_system(&mut disks, &["/".into()]);
        assert!(disks[0].system);
    }

    #[test]
    fn an_unknown_target_flags_nothing() {
        let mut disks = vec![disk("a", &[r"D:\"])];
        mark_system(&mut disks, &[r"C:\".into()]);
        assert!(!disks[0].system);
    }

    /// The app sends disks to the UI as they are: the field names are its contract.
    #[test]
    fn disks_serialize_in_camel_case() {
        let mut d = disk("sdb", &["/media/KEY"]);
        d.bus = Bus::Usb;
        d.partitions[0].volumes.push(Volume::default());
        let json = serde_json::to_value(&d).unwrap();
        for key in [
            "id",
            "path",
            "model",
            "sizeBytes",
            "bus",
            "removable",
            "system",
            "partitions",
        ] {
            assert!(json.get(key).is_some(), "missing {key}: {json}");
        }
        assert_eq!(json["bus"], "usb");
        let part = &json["partitions"][0];
        for key in [
            "id",
            "path",
            "sizeBytes",
            "filesystem",
            "label",
            "mountPoints",
            "freeBytes",
            "volumes",
        ] {
            assert!(part.get(key).is_some(), "missing partition {key}: {part}");
        }
        assert!(part["volumes"][0].get("mountPoints").is_some());
    }

    #[test]
    fn names_are_the_labels_the_user_sees() {
        let volume = |label: &str, mount: &str| Volume {
            label: Some(label.into()),
            mount_points: vec![mount.into()],
            ..Default::default()
        };
        let mut mac = disk("disk0", &[]);
        mac.partitions[0].volumes = vec![
            volume("Macintosh HD", "/"),
            volume("Macintosh HD - Data", "/System/Volumes/Data"),
            volume("Recovery", "/Volumes/Recovery"),
        ];
        assert_eq!(mac.volume_names(), ["Macintosh HD"]);

        let mut key = disk("disk4", &[]);
        key.partitions[0].label = Some("EFI".into());
        key.partitions.push(Partition {
            label: Some("Mon Disque".into()),
            ..Default::default()
        });
        assert_eq!(key.volume_names(), ["Mon Disque"]);
        assert!(disk("blank", &[]).volume_names().is_empty());
    }

    #[test]
    fn space_and_filesystem_come_from_the_known_partitions() {
        let part = |size_bytes, fs: Option<&str>, free_bytes| Partition {
            size_bytes,
            filesystem: fs.map(str::to_string),
            free_bytes,
            ..Default::default()
        };
        let mut d = disk("sdb", &[]);
        d.partitions = vec![
            part(200, Some("fat"), None),
            part(1000, Some("exfat"), Some(400)),
            part(500, Some("ntfs"), Some(100)),
            part(9000, None, None),
        ];
        assert_eq!(d.main_filesystem(), Some("exfat"));
        assert_eq!(d.measured_space(), Some((1500, 500)));
        d.partitions.truncate(1);
        assert_eq!(d.measured_space(), None);
    }

    #[test]
    fn filesystem_names_are_normalized() {
        assert_eq!(normalize_fs("msdos").as_deref(), Some("fat"));
        assert_eq!(normalize_fs("FAT32").as_deref(), Some("fat"));
        assert_eq!(normalize_fs("vfat").as_deref(), Some("fat"));
        assert_eq!(normalize_fs("exFAT").as_deref(), Some("exfat"));
        assert_eq!(normalize_fs("NTFS").as_deref(), Some("ntfs"));
        assert_eq!(normalize_fs("crypto_LUKS").as_deref(), Some("luks"));
        assert_eq!(normalize_fs(" "), None);
    }

    /// The disk hosting the OS root is found and flagged on every platform.
    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn the_root_disk_is_listed_and_protected() {
        let disks = list_disks();
        assert!(!disks.is_empty(), "no disk listed");
        let system: Vec<_> = disks.iter().filter(|d| d.system).collect();
        assert!(
            !system.is_empty(),
            "the disk hosting the OS was not found: {disks:#?}"
        );
        let root = if cfg!(windows) {
            format!(
                "{}\\",
                std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())
            )
        } else {
            "/".to_string()
        };
        assert!(
            system.iter().any(|d| d
                .mount_points()
                .any(|m| normalize_path(m) == normalize_path(&root))),
            "no system disk is mounted at {root}: {system:#?}"
        );
        assert!(
            system.iter().any(|d| d.measured_space().is_some()),
            "the free space of the system disk is unknown: {system:#?}"
        );
    }
}
