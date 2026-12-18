//! Prints every disk with its partitions, volumes and mount points.
//! `cargo run -p anubis-disk --example list_disks`
fn main() {
    for d in anubis_disk::list_disks() {
        println!(
            "{:<20} {:<30} {:>8.1} GB  {:?}  removable={} system={}",
            d.path,
            d.model,
            d.size_bytes as f64 / 1e9,
            d.bus,
            d.removable,
            d.system
        );
        for p in &d.partitions {
            println!(
                "  {:<38} {:>8.1} GB  {:<6} {:<16} {:?}",
                p.path,
                p.size_bytes as f64 / 1e9,
                p.filesystem.as_deref().unwrap_or("-"),
                p.label.as_deref().unwrap_or("-"),
                p.mount_points
            );
            for v in &p.volumes {
                println!(
                    "    {:<36} {:<6} {:<16} {:?}",
                    v.path,
                    v.filesystem.as_deref().unwrap_or("-"),
                    v.label.as_deref().unwrap_or("-"),
                    v.mount_points
                );
            }
        }
    }
}
