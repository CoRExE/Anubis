//! Unmounting a disk's volumes before raw writes, and mounting them back after.
//!
//! Writing under a mounted filesystem corrupts it: the OS keeps its own idea
//! of what the sectors hold. [`Unmounted::disk`] unmounts every mounted
//! partition and volume of a disk, and the guard mounts them back when it is
//! dropped. A volume that will not unmount, because a program uses it,
//! stops the operation before anything is written.
//!
//! Windows does this differently: volumes are locked and dismounted through
//! their own handles (see `sys_windows`).

use anubis_disk::Disk;
use anubis_i18n::t;
use anyhow::Result;
use std::process::Command;

/// A volume to unmount: its device, and where it is mounted.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Mounted {
    pub device: String,
    pub mount_points: Vec<String>,
}

/// Every mounted partition and volume of the disk, in on-disk order.
pub(super) fn mounted(disk: &Disk) -> Vec<Mounted> {
    disk.partitions
        .iter()
        .flat_map(|p| {
            std::iter::once((&p.path, &p.mount_points))
                .chain(p.volumes.iter().map(|v| (&v.path, &v.mount_points)))
        })
        .filter(|(_, points)| !points.is_empty())
        .map(|(device, points)| Mounted {
            device: device.clone(),
            mount_points: points.clone(),
        })
        .collect()
}

/// Holds a disk's volumes unmounted; mounts them back when dropped.
pub(super) struct Unmounted {
    volumes: Vec<Mounted>,
}

impl Unmounted {
    /// Unmounts every mounted volume of the disk. On failure, the volumes
    /// already unmounted are mounted back and nothing is held.
    pub fn disk(disk: &Disk) -> Result<Self> {
        let mut guard = Self {
            volumes: Vec::new(),
        };
        for volume in mounted(disk) {
            unmount(&volume)?;
            guard.volumes.push(volume);
        }
        Ok(guard)
    }
}

impl Drop for Unmounted {
    fn drop(&mut self) {
        for volume in self.volumes.iter().rev() {
            if let Err(e) = mount(volume) {
                tracing::warn!(
                    "{}",
                    t!(
                        "legit.io.remount_failed",
                        volume = volume.device,
                        error = format!("{e:#}")
                    )
                );
            }
        }
    }
}

/// Runs a system tool; its own message explains a failure (which program
/// holds the volume, for instance).
fn run(program: &str, args: &[&str]) -> Result<()> {
    let output = Command::new(program).args(args).output()?;
    if output.status.success() {
        return Ok(());
    }
    let mut message = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if message.is_empty() {
        message = String::from_utf8_lossy(&output.stdout).trim().to_string();
    }
    anyhow::bail!("{program}: {message}")
}

#[cfg(target_os = "macos")]
fn unmount(volume: &Mounted) -> Result<()> {
    run("diskutil", &["unmount", &volume.device]).map_err(|e| busy(volume, e))
}

#[cfg(target_os = "macos")]
fn mount(volume: &Mounted) -> Result<()> {
    run("diskutil", &["mount", &volume.device])
}

/// Each mount point is unmounted: a device mounted twice needs both gone.
#[cfg(not(target_os = "macos"))]
fn unmount(volume: &Mounted) -> Result<()> {
    for point in &volume.mount_points {
        run("umount", &[point]).map_err(|e| busy(volume, e))?;
    }
    Ok(())
}

/// Mounted back at its first mount point, with default options.
#[cfg(not(target_os = "macos"))]
fn mount(volume: &Mounted) -> Result<()> {
    run("mount", &[&volume.device, &volume.mount_points[0]])
}

fn busy(volume: &Mounted, error: anyhow::Error) -> anyhow::Error {
    super::VolumeBusy {
        volume: volume.mount_points[0].clone(),
        message: t!(
            "legit.io.unmount_failed",
            volume = volume.device,
            mount_point = volume.mount_points[0],
            error = format!("{error:#}")
        ),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use anubis_disk::{Bus, Partition, Volume};

    #[test]
    fn only_mounted_partitions_and_volumes_are_unmounted() {
        let disk = Disk {
            id: "disk4".into(),
            path: "/dev/rdisk4".into(),
            model: String::new(),
            size_bytes: 1 << 30,
            bus: Bus::Usb,
            removable: true,
            system: false,
            partitions: vec![
                Partition {
                    path: "/dev/disk4s1".into(),
                    mount_points: vec!["/Volumes/EFI".into()],
                    ..Default::default()
                },
                Partition {
                    path: "/dev/disk4s2".into(),
                    volumes: vec![
                        Volume {
                            path: "/dev/disk5s1".into(),
                            mount_points: vec!["/Volumes/Data".into()],
                            ..Default::default()
                        },
                        Volume {
                            path: "/dev/disk5s2".into(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            ],
        };
        let devices: Vec<_> = mounted(&disk).into_iter().map(|m| m.device).collect();
        assert_eq!(devices, ["/dev/disk4s1", "/dev/disk5s1"]);
    }

    #[test]
    fn a_disk_without_mounts_needs_nothing() {
        let disk = Disk {
            id: "sdb".into(),
            path: "/dev/sdb".into(),
            model: String::new(),
            size_bytes: 1 << 30,
            bus: Bus::Usb,
            removable: true,
            system: false,
            partitions: vec![Partition {
                path: "/dev/sdb1".into(),
                ..Default::default()
            }],
        };
        assert!(Unmounted::disk(&disk).unwrap().volumes.is_empty());
    }
}
