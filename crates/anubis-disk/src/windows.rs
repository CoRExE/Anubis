//! Windows: the Storage module cmdlets (`Get-Disk`, `Get-Partition`,
//! `Get-Volume`) read through PowerShell as one JSON document.

use serde_json::Value;

use crate::{Bus, Disk, Partition, list_field, normalize_fs, str_field, u64_field};

#[cfg(target_os = "windows")]
const SCRIPT: &str = "$ErrorActionPreference = 'SilentlyContinue'; \
[pscustomobject]@{ \
  disks = @(Get-Disk | Select-Object Number, FriendlyName, Size, @{n='BusType'; e={[string]$_.BusType}}); \
  partitions = @(Get-Partition | Select-Object DiskNumber, PartitionNumber, Size, AccessPaths); \
  volumes = @(Get-Volume | Select-Object Path, FileSystem, FileSystemLabel, SizeRemaining) \
} | ConvertTo-Json -Depth 4 -Compress";

#[cfg(target_os = "windows")]
pub(crate) fn list() -> Vec<Disk> {
    crate::run(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", SCRIPT],
    )
    .and_then(|out| serde_json::from_str(&out).ok())
    .map(|storage| parse(&storage))
    .unwrap_or_default()
}

pub(crate) fn parse(storage: &Value) -> Vec<Disk> {
    let partitions = list_field(storage, "partitions");
    let volumes = list_field(storage, "volumes");

    let mut disks: Vec<Disk> = list_field(storage, "disks")
        .into_iter()
        .filter(|d| u64_field(d, "Size") > 0)
        .map(|d| {
            let number = u64_field(d, "Number");
            let bus = bus(&str_field(d, "BusType").unwrap_or_default());
            let mut parts: Vec<(u64, Partition)> = partitions
                .iter()
                .filter(|p| u64_field(p, "DiskNumber") == number)
                .map(|p| {
                    (
                        u64_field(p, "PartitionNumber"),
                        partition(p, number, &volumes),
                    )
                })
                .collect();
            parts.sort_by_key(|(n, _)| *n);
            Disk {
                id: format!("PhysicalDrive{number}"),
                path: format!(r"\\.\PhysicalDrive{number}"),
                model: str_field(d, "FriendlyName").unwrap_or_default(),
                size_bytes: u64_field(d, "Size"),
                removable: matches!(bus, Bus::Usb | Bus::Sd),
                bus,
                system: false,
                partitions: parts.into_iter().map(|(_, p)| p).collect(),
            }
        })
        .collect();
    disks.sort_by_key(|d| {
        d.id.trim_start_matches("PhysicalDrive")
            .parse::<u64>()
            .unwrap_or(0)
    });
    disks
}

fn partition(p: &Value, disk: u64, volumes: &[&Value]) -> Partition {
    let number = u64_field(p, "PartitionNumber");
    let access: Vec<String> = list_field(p, "AccessPaths")
        .into_iter()
        .filter_map(|a| a.as_str().map(str::to_string))
        .collect();
    // Volume GUID paths (\\?\Volume{…}\) link the partition to its volume;
    // the other access paths are drive letters and folder mount points.
    let (guids, mount_points): (Vec<String>, Vec<String>) =
        access.into_iter().partition(|a| a.starts_with(r"\\?\"));
    let volume = volumes.iter().find(|v| {
        str_field(v, "Path").is_some_and(|path| guids.iter().any(|g| g.eq_ignore_ascii_case(&path)))
    });

    let letter = mount_points
        .iter()
        .find(|m| m.len() <= 3 && m.as_bytes().get(1) == Some(&b':'))
        .map(|m| m[..2].to_uppercase());
    // Paths open without the trailing backslash: with it, CreateFile opens
    // the root directory instead of the volume.
    let (id, path) = match (&letter, guids.first()) {
        (Some(l), _) => (l.clone(), format!(r"\\.\{l}")),
        (None, Some(guid)) => (
            format!("Partition{number}"),
            guid.trim_end_matches('\\').to_string(),
        ),
        (None, None) => (
            format!("Partition{number}"),
            format!(r"\\?\GLOBALROOT\Device\Harddisk{disk}\Partition{number}"),
        ),
    };

    Partition {
        id,
        path,
        size_bytes: u64_field(p, "Size"),
        filesystem: volume
            .and_then(|v| str_field(v, "FileSystem"))
            .and_then(|f| normalize_fs(&f)),
        label: volume.and_then(|v| str_field(v, "FileSystemLabel")),
        mount_points,
        // An unreadable volume has no filesystem and reports 0 bytes free.
        free_bytes: volume
            .filter(|v| str_field(v, "FileSystem").is_some() && !v["SizeRemaining"].is_null())
            .map(|v| u64_field(v, "SizeRemaining")),
        volumes: Vec::new(),
    }
}

/// `BusType` as its name or as the MSFT_Disk number, depending on the PowerShell version.
fn bus(kind: &str) -> Bus {
    match kind {
        "USB" | "7" => Bus::Usb,
        "SATA" | "11" => Bus::Sata,
        "ATA" | "ATAPI" | "2" | "3" => Bus::Ata,
        "NVMe" | "17" => Bus::Nvme,
        "SCSI" | "SAS" | "iSCSI" | "Fibre Channel" | "RAID" | "1" | "6" | "8" | "9" | "10" => {
            Bus::Scsi
        }
        "SD" | "MMC" | "12" | "13" => Bus::Sd,
        "Virtual" | "File Backed Virtual" | "14" | "15" => Bus::Virtual,
        _ => Bus::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An NVMe system disk (EFI, C:, recovery), a USB key with a lone
    /// partition and an empty card reader.
    fn fixture() -> Vec<Disk> {
        parse(&serde_json::from_str(include_str!("../fixtures/windows.json")).unwrap())
    }

    #[test]
    fn physical_disks_are_listed_in_order() {
        let ids: Vec<_> = fixture().into_iter().map(|d| d.path).collect();
        assert_eq!(ids, [r"\\.\PhysicalDrive0", r"\\.\PhysicalDrive1"]);
    }

    #[test]
    fn the_system_disk_lists_every_partition() {
        let d = &fixture()[0];
        assert_eq!(d.model, "Samsung SSD 970 EVO Plus 1TB");
        assert_eq!(d.bus, Bus::Nvme);
        assert!(!d.removable);
        let ids: Vec<_> = d.partitions.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["Partition1", "Partition2", "C:", "Partition4"]);

        let c = &d.partitions[2];
        assert_eq!(c.path, r"\\.\C:");
        assert_eq!(c.filesystem.as_deref(), Some("ntfs"));
        assert_eq!(c.mount_points, [r"C:\"]);

        let efi = &d.partitions[0];
        assert_eq!(
            efi.path,
            r"\\?\Volume{3c0f8d8a-0000-0000-0000-100000000000}"
        );
        assert_eq!(efi.filesystem.as_deref(), Some("fat"));
        assert!(efi.mount_points.is_empty());

        // The reserved partition has no volume at all.
        let msr = &d.partitions[1];
        assert_eq!(msr.path, r"\\?\GLOBALROOT\Device\Harddisk0\Partition2");
        assert_eq!(msr.filesystem, None);
    }

    #[test]
    fn a_usb_key_is_removable_with_its_letter() {
        let d = &fixture()[1];
        assert_eq!(d.bus, Bus::Usb);
        assert!(d.removable);
        let p = &d.partitions[0];
        assert_eq!(p.id, "E:");
        assert_eq!(p.filesystem.as_deref(), Some("exfat"));
        assert_eq!(p.label.as_deref(), Some("KEY"));
        assert_eq!(p.mount_points, [r"E:\"]);
        assert_eq!(p.free_bytes, Some(12_884_901_888));
    }

    /// With a single disk and partition, older PowerShell may emit objects instead of arrays.
    #[test]
    fn lone_objects_count_as_lists() {
        let storage = serde_json::json!({
            "disks": {"Number": 0, "FriendlyName": "VBOX HARDDISK", "Size": 53687091200u64, "BusType": "SATA"},
            "partitions": {"DiskNumber": 0, "PartitionNumber": 1, "Size": 53686042624u64,
                           "AccessPaths": [r"C:\", r"\\?\Volume{aa}\"]},
            "volumes": {"Path": r"\\?\Volume{aa}\", "FileSystem": "NTFS", "FileSystemLabel": ""}
        });
        let d = &parse(&storage)[0];
        assert_eq!(d.bus, Bus::Sata);
        assert_eq!(d.partitions[0].id, "C:");
        assert_eq!(d.partitions[0].filesystem.as_deref(), Some("ntfs"));
        assert_eq!(d.partitions[0].label, None);
    }
}
