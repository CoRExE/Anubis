//! Linux: one `lsblk -J` call gives the whole tree, from disks down to
//! LUKS and LVM layers, with mount points read from the kernel.

use serde_json::Value;

use crate::{
    Bus, Disk, Partition, Volume, bool_field, list_field, normalize_fs, str_field, u64_field,
};

#[cfg(target_os = "linux")]
pub(crate) fn list() -> Vec<Disk> {
    const COLUMNS: &str = "NAME,PATH,TYPE,SIZE,MODEL,TRAN,RM,HOTPLUG,FSTYPE,LABEL";
    // MOUNTPOINTS (every mount of a device) needs util-linux 2.37; older
    // versions only know MOUNTPOINT.
    ["MOUNTPOINTS", "MOUNTPOINT"]
        .iter()
        .find_map(|mounts| crate::run("lsblk", &["-J", "-b", "-o", &format!("{COLUMNS},{mounts}")]))
        .and_then(|out| serde_json::from_str(&out).ok())
        .map(|tree| parse(&tree))
        .unwrap_or_default()
}

pub(crate) fn parse(tree: &Value) -> Vec<Disk> {
    list_field(tree, "blockdevices")
        .into_iter()
        .filter(|d| is_disk(d))
        .map(disk)
        .collect()
}

/// Whole disks with media; RAM-backed devices (zram, ram) are disks to lsblk too.
fn is_disk(d: &Value) -> bool {
    let name = str_field(d, "name").unwrap_or_default();
    str_field(d, "type").as_deref() == Some("disk")
        && u64_field(d, "size") > 0
        && !name.starts_with("zram")
        && !name.starts_with("ram")
}

fn disk(d: &Value) -> Disk {
    let id = str_field(d, "name").unwrap_or_default();
    let children = list_field(d, "children");
    let (parts, layers): (Vec<&Value>, Vec<&Value>) = children
        .into_iter()
        .partition(|c| str_field(c, "type").as_deref() == Some("part"));

    let mut partitions: Vec<Partition> = parts.into_iter().map(partition).collect();
    // A disk used without a partition table, formatted directly or as a LUKS
    // or LVM member: show the disk itself as its only partition.
    if partitions.is_empty() && (!layers.is_empty() || has_content(d)) {
        partitions.push(partition(d));
    }

    Disk {
        path: str_field(d, "path").unwrap_or_else(|| format!("/dev/{id}")),
        model: str_field(d, "model").unwrap_or_default(),
        size_bytes: u64_field(d, "size"),
        bus: bus(str_field(d, "tran").as_deref(), &id),
        removable: bool_field(d, "rm") || bool_field(d, "hotplug"),
        system: false,
        partitions,
        id,
    }
}

fn has_content(d: &Value) -> bool {
    str_field(d, "fstype").is_some() || !mount_points(d).is_empty()
}

fn partition(p: &Value) -> Partition {
    let id = str_field(p, "name").unwrap_or_default();
    let mut volumes = Vec::new();
    for child in list_field(p, "children") {
        stack(child, &mut volumes);
    }
    Partition {
        path: str_field(p, "path").unwrap_or_else(|| format!("/dev/{id}")),
        size_bytes: u64_field(p, "size"),
        filesystem: str_field(p, "fstype").and_then(|f| normalize_fs(&f)),
        label: str_field(p, "label"),
        mount_points: mount_points(p),
        free_bytes: None,
        volumes,
        id,
    }
}

/// Flattens the layers stacked on a partition (LUKS, LVM, RAID) into volumes.
fn stack(node: &Value, out: &mut Vec<Volume>) {
    let id = str_field(node, "name").unwrap_or_default();
    out.push(Volume {
        path: str_field(node, "path").unwrap_or_else(|| format!("/dev/{id}")),
        filesystem: str_field(node, "fstype").and_then(|f| normalize_fs(&f)),
        label: str_field(node, "label"),
        mount_points: mount_points(node),
        id,
    });
    for child in list_field(node, "children") {
        stack(child, out);
    }
}

/// `mountpoints` (a list that may hold nulls) or the older single `mountpoint`.
fn mount_points(node: &Value) -> Vec<String> {
    let mut mounts: Vec<String> = match node.get("mountpoints") {
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|m| m.as_str())
            .filter(|m| !m.is_empty())
            .map(str::to_string)
            .collect(),
        _ => str_field(node, "mountpoint").into_iter().collect(),
    };
    // Swap shows up as "[SWAP]": not a place in the filesystem.
    mounts.retain(|m| m.starts_with('/'));
    mounts
}

fn bus(tran: Option<&str>, name: &str) -> Bus {
    match tran {
        Some("usb") => Bus::Usb,
        Some("sata") => Bus::Sata,
        Some("ata") => Bus::Ata,
        Some("nvme") => Bus::Nvme,
        Some("sas" | "scsi" | "spi" | "fc" | "iscsi") => Bus::Scsi,
        Some("mmc") => Bus::Sd,
        _ if name.starts_with("mmcblk") => Bus::Sd,
        _ if name.starts_with("nvme") => Bus::Nvme,
        _ if name.starts_with("vd") || name.starts_with("xvd") => Bus::Virtual,
        _ => Bus::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Recent util-linux: an NVMe system disk with LUKS and LVM, a USB key,
    /// a card formatted without partition table, zram and a loop device.
    fn fixture() -> Vec<Disk> {
        parse(&serde_json::from_str(include_str!("../fixtures/linux.json")).unwrap())
    }

    #[test]
    fn only_whole_disks_with_media_are_listed() {
        let ids: Vec<_> = fixture().into_iter().map(|d| d.id).collect();
        assert_eq!(ids, ["nvme0n1", "sda", "mmcblk0"]);
    }

    #[test]
    fn the_system_disk_shows_its_luks_and_lvm_layers() {
        let d = &fixture()[0];
        assert_eq!(d.path, "/dev/nvme0n1");
        assert_eq!(d.model, "Samsung SSD 980 PRO 1TB");
        assert_eq!(d.bus, Bus::Nvme);
        assert!(!d.removable);
        assert_eq!(d.partitions.len(), 2);

        let efi = &d.partitions[0];
        assert_eq!(efi.filesystem.as_deref(), Some("fat"));
        assert_eq!(efi.mount_points, ["/boot/efi"]);

        let main = &d.partitions[1];
        assert_eq!(main.filesystem.as_deref(), Some("luks"));
        let layers: Vec<_> = main.volumes.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(layers, ["luks-root", "vg-root", "vg-swap"]);
        assert_eq!(main.volumes[1].filesystem.as_deref(), Some("btrfs"));
        assert_eq!(main.volumes[1].mount_points, ["/", "/home"]);
        assert!(
            main.volumes[2].mount_points.is_empty(),
            "[SWAP] is not a mount point"
        );
    }

    #[test]
    fn a_usb_key_is_removable() {
        let d = &fixture()[1];
        assert_eq!(d.bus, Bus::Usb);
        assert!(d.removable);
        assert_eq!(d.size_bytes, 30_752_636_928);
        let p = &d.partitions[0];
        assert_eq!(p.path, "/dev/sda1");
        assert_eq!(p.filesystem.as_deref(), Some("exfat"));
        assert_eq!(p.label.as_deref(), Some("KEY"));
        assert_eq!(p.mount_points, ["/media/user/KEY"]);
    }

    #[test]
    fn a_disk_without_partition_table_is_its_own_partition() {
        let d = &fixture()[2];
        assert_eq!(d.bus, Bus::Sd);
        assert_eq!(d.partitions.len(), 1);
        assert_eq!(d.partitions[0].path, "/dev/mmcblk0");
        assert_eq!(d.partitions[0].filesystem.as_deref(), Some("fat"));
    }

    /// util-linux before 2.37: strings everywhere and a single MOUNTPOINT.
    #[test]
    fn old_lsblk_output_is_understood() {
        let tree = serde_json::json!({"blockdevices": [{
            "name": "sda", "path": "/dev/sda", "type": "disk", "size": "500107862016",
            "model": "WDC WD5000", "tran": "sata", "rm": "0", "hotplug": "0",
            "fstype": null, "label": null, "mountpoint": null,
            "children": [{
                "name": "sda1", "path": "/dev/sda1", "type": "part", "size": "500106813440",
                "fstype": "ext4", "label": null, "mountpoint": "/"
            }]
        }]});
        let d = &parse(&tree)[0];
        assert_eq!(d.size_bytes, 500_107_862_016);
        assert_eq!(d.bus, Bus::Sata);
        assert!(!d.removable);
        assert_eq!(d.partitions[0].mount_points, ["/"]);
        assert_eq!(d.partitions[0].filesystem.as_deref(), Some("ext4"));
    }
}
