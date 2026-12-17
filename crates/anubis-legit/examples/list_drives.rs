//! Affiche les disques détectés et ceux protégés (OS / exécutable).
//! `cargo run -p anubis-legit --example list_drives`
fn main() {
    anubis_legit::i18n::init();
    println!("protégés : {:?}", anubis_legit::drives::protected_disks());
    for d in anubis_legit::drives::list_physical_drives() {
        println!(
            "{:<14} {:<32} {:>8.1} GB  amovible={:<5} système={}",
            d.path,
            d.model,
            d.size_bytes as f64 / 1e9,
            d.removable,
            d.system
        );
    }
}
