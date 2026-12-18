//! Lists the detected drives and the protected ones (OS / executable).
//! `cargo run -p anubis-legit --example list_drives`
fn main() {
    anubis_i18n::init_from_system();
    println!("protected: {:?}", anubis_legit::drives::protected_disks());
    for d in anubis_legit::drives::list_physical_drives() {
        println!(
            "{:<14} {:<32} {:>8.1} GB  removable={:<5} system={}",
            d.path,
            d.model,
            d.size_bytes as f64 / 1e9,
            d.removable,
            d.system
        );
    }
}
