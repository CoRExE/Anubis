//! macOS: `diskutil list -plist` for the layout, `diskutil info -plist` for
//! model, bus and filesystem type. Property lists are converted to JSON with
//! `plutil`, which ships with the OS.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::{
    Bus, Disk, Partition, Volume, bool_field, list_field, normalize_fs, str_field, u64_field,
};

#[cfg(target_os = "macos")]
pub(crate) fn list() -> Vec<Disk> {
    let Some(layout) = diskutil(&["list"]) else {
        return Vec::new();
    };
    parse(&layout, |id| diskutil(&["info", id]))
}

/// Runs `diskutil <verb> -plist [args]` and returns the property list as JSON.
#[cfg(target_os = "macos")]
fn diskutil(args: &[&str]) -> Option<Value> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    // -plist must come right after the verb: `diskutil info disk0 -plist` fails.
    let (verb, rest) = args.split_first()?;
    let plist = Command::new("diskutil")
        .arg(verb)
        .arg("-plist")
        .args(rest)
        .output()
        .ok()
        .filter(|o| o.status.success())?
        .stdout;
    let mut plutil = Command::new("plutil")
        .args(["-convert", "json", "-o", "-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    plutil.stdin.take()?.write_all(&plist).ok()?;
    let out = plutil.wait_with_output().ok()?;
    out.status
        .success()
        .then(|| serde_json::from_slice(&out.stdout).ok())
        .flatten()
}

/// Builds the disks from `diskutil list` output; `info` answers `diskutil info` for an identifier.
pub(crate) fn parse(layout: &Value, info: impl Fn(&str) -> Option<Value>) -> Vec<Disk> {
    let entries = list_field(layout, "AllDisksAndPartitions");

    // APFS containers are synthesized disks: attach their volumes to the
    // partition that physically stores them.
    let mut apfs: HashMap<String, Vec<Volume>> = HashMap::new();
    for container in entries.iter().filter(|e| e.get("APFSVolumes").is_some()) {
        let volumes = apfs_volumes(container);
        for store in list_field(container, "APFSPhysicalStores") {
            if let Some(id) = str_field(store, "DeviceIdentifier") {
                apfs.entry(id).or_default().extend(volumes.iter().cloned());
            }
        }
    }

    let mut disks = Vec::new();
    for entry in entries.iter().filter(|e| e.get("APFSVolumes").is_none()) {
        let Some(id) = str_field(entry, "DeviceIdentifier") else {
            continue;
        };
        let details = info(&id).unwrap_or(Value::Null);
        let bus_name = str_field(&details, "BusProtocol").unwrap_or_default();
        if bus_name == "Disk Image" {
            continue;
        }

        let mut partitions: Vec<Partition> = list_field(entry, "Partitions")
            .into_iter()
            .filter_map(|p| partition(p, &mut apfs, &info))
            .collect();
        // Formatted without a partition table: the disk itself carries the filesystem.
        if partitions.is_empty()
            && (str_field(entry, "MountPoint").is_some()
                || str_field(entry, "VolumeName").is_some())
        {
            partitions.extend(partition(entry, &mut apfs, &|_: &str| {
                Some(details.clone())
            }));
        }

        let size = match u64_field(entry, "Size") {
            0 => u64_field(&details, "TotalSize"),
            n => n,
        };
        let model = str_field(&details, "MediaName")
            .or_else(|| {
                str_field(&details, "IORegistryEntryName")
                    .map(|n| n.trim_end_matches(" Media").to_string())
            })
            .unwrap_or_default();

        disks.push(Disk {
            path: format!("/dev/r{id}"),
            id,
            model,
            size_bytes: size,
            bus: bus(&bus_name),
            removable: bool_field(&details, "RemovableMediaOrExternalDevice")
                || details.get("Internal") == Some(&Value::Bool(false)),
            system: false,
            partitions,
        });
    }
    disks
}

fn partition(
    p: &Value,
    apfs: &mut HashMap<String, Vec<Volume>>,
    info: &impl Fn(&str) -> Option<Value>,
) -> Option<Partition> {
    let id = str_field(p, "DeviceIdentifier")?;
    let volumes = apfs.remove(&id).unwrap_or_default();
    let filesystem = if volumes.is_empty() {
        // Only plain partitions need `diskutil info`: the layout does not
        // tell exFAT from FAT, nor HFS+ from an empty Apple_HFS slot.
        info(&id)
            .and_then(|i| str_field(&i, "FilesystemType"))
            .and_then(|fs| normalize_fs(&fs))
    } else {
        Some("apfs".to_string())
    };
    Some(Partition {
        path: format!("/dev/{id}"),
        size_bytes: u64_field(p, "Size"),
        filesystem,
        label: str_field(p, "VolumeName"),
        mount_points: str_field(p, "MountPoint").into_iter().collect(),
        free_bytes: None,
        volumes,
        id,
    })
}

fn apfs_volumes(container: &Value) -> Vec<Volume> {
    let volumes = list_field(container, "APFSVolumes");
    // A mounted system snapshot is listed as a volume of its own and as part
    // of the volume it belongs to: keep it only on the latter.
    let snapshots: HashSet<String> = volumes
        .iter()
        .flat_map(|v| list_field(v, "MountedSnapshots"))
        .filter_map(|s| str_field(s, "SnapshotBSD"))
        .collect();
    volumes
        .into_iter()
        .filter_map(|v| {
            let id = str_field(v, "DeviceIdentifier")?;
            if snapshots.contains(&id) {
                return None;
            }
            let mut mount_points: Vec<String> = str_field(v, "MountPoint").into_iter().collect();
            for snap in list_field(v, "MountedSnapshots") {
                if let Some(m) = str_field(snap, "SnapshotMountPoint") {
                    if !mount_points.contains(&m) {
                        mount_points.push(m);
                    }
                }
            }
            Some(Volume {
                path: format!("/dev/{id}"),
                id,
                filesystem: Some("apfs".to_string()),
                label: str_field(v, "VolumeName"),
                mount_points,
            })
        })
        .collect()
}

fn bus(protocol: &str) -> Bus {
    match protocol {
        "USB" => Bus::Usb,
        "SATA" => Bus::Sata,
        "ATA" => Bus::Ata,
        "NVMe" => Bus::Nvme,
        "PCI-Express" | "PCI" => Bus::Pcie,
        "SAS" | "SCSI" | "Fibre Channel Interface" => Bus::Scsi,
        "Secure Digital" => Bus::Sd,
        "Thunderbolt" => Bus::Thunderbolt,
        "Apple Fabric" => Bus::Fabric,
        "Virtual Interface" => Bus::Virtual,
        _ => Bus::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An Apple silicon Mac with an APFS system disk, a USB key formatted
    /// exFAT and a mounted disk image.
    fn fixture() -> Vec<Disk> {
        let f: Value = serde_json::from_str(include_str!("../fixtures/macos.json")).unwrap();
        parse(&f["list"], |id| f["info"].get(id).cloned())
    }

    #[test]
    fn whole_disks_are_listed_without_containers_or_images() {
        let ids: Vec<_> = fixture().into_iter().map(|d| d.id).collect();
        assert_eq!(ids, ["disk0", "disk4"]);
    }

    #[test]
    fn the_internal_disk_is_described() {
        let d = &fixture()[0];
        assert_eq!(d.path, "/dev/rdisk0");
        assert_eq!(d.model, "APPLE SSD AP0256Z");
        assert_eq!(d.size_bytes, 251_000_193_024);
        assert_eq!(d.bus, Bus::Fabric);
        assert!(!d.removable);
        assert_eq!(d.partitions.len(), 3);
    }

    #[test]
    fn apfs_volumes_hang_under_their_physical_store() {
        let d = &fixture()[0];
        let store = &d.partitions[1];
        assert_eq!(store.id, "disk0s2");
        assert_eq!(store.filesystem.as_deref(), Some("apfs"));
        let names: Vec<_> = store
            .volumes
            .iter()
            .filter_map(|v| v.label.as_deref())
            .collect();
        assert_eq!(names, ["Macintosh HD", "Preboot", "Macintosh HD - Data"]);
        // The sealed snapshot mounted at / is reported on its volume, once.
        assert_eq!(store.volumes[0].mount_points, ["/"]);
        assert!(d.mount_points().any(|m| m == "/System/Volumes/Data"));
    }

    #[test]
    fn a_usb_key_reports_its_filesystem_and_mount_point() {
        let d = &fixture()[1];
        assert_eq!(d.model, "SanDisk Ultra Fit");
        assert_eq!(d.bus, Bus::Usb);
        assert!(d.removable);
        let p = &d.partitions[0];
        assert_eq!(p.path, "/dev/disk4s1");
        assert_eq!(p.filesystem.as_deref(), Some("exfat"));
        assert_eq!(p.label.as_deref(), Some("KEY"));
        assert_eq!(p.mount_points, ["/Volumes/KEY"]);
    }
}
