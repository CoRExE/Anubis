# DiskLegit 🕵️‍♂️🔍

*[English](README.md) · Français*

**DiskLegit** est un outil en ligne de commande (CLI) écrit en Rust qui permet de détecter les clés USB et disques durs falsifiés (Spoofing de capacité).
Contrairement aux outils classiques qui écrivent sur l'intégralité du disque (processus destructif et extrêmement long), DiskLegit utilise un algorithme intelligent de **Spot-Checking non destructif**.

## 🚀 Fonctionnalités

* **Spot-Checking Intelligent :** Vérifie la capacité réelle d'un périphérique en quelques secondes en écrivant uniquement sur des points de contrôle stratégiques.
* **Non Destructif :** Sauvegarde le contenu original du bloc avant le test, et le restaure immédiatement après. Vous ne perdez pas vos données.
* **Multiplateforme :** 
  * 🐧 **Linux** (Support natif de `/dev/sdX` et `/dev/nvmeX` ; les partitions montées sont démontées pour le test puis remontées)
  * 🍏 **macOS** (Support natif via `/dev/rdiskX` ; les volumes sont démontés pour le test puis remontés)
  * 🪟 **Windows** (Support natif via le disque physique `\\.\PhysicalDriveN`, après verrouillage et démontage de chacun de ses volumes avec `FSCTL_LOCK_VOLUME`)
* **Interface intuitive :** Barres de progression, menus interactifs et rapports colorés.

## 🛠️ Comment ça marche ?

Les clés USB contrefaites ("Fake Flash") sont programmées pour mentir au système d'exploitation en déclarant une fausse capacité (ex: 2 To alors qu'elles ne contiennent qu'une puce de 32 Go). Lorsqu'on écrit au-delà de 32 Go, les anciennes données sont écrasées cycliquement, corrompant les fichiers.

**DiskLegit** court-circuite le système de fichiers en utilisant du **Direct I/O** (accès bas niveau). Il effectue une passe de vérification en 3 phases pour contrer la réécriture cyclique :
1. **Injection** : Écrit des marqueurs aléatoires de 4 Ko à intervalles réguliers sur toute la capacité déclarée.
2. **Vérification** : Relit chaque marqueur pour vérifier si les données correspondent ou si elles ont été corrompues/écrasées par le firmware menteur.
3. **Restauration** : Restitue les données originales précédemment sauvegardées en mémoire.

Si des points de contrôle échouent, DiskLegit calcule avec précision la **véritable capacité** de la puce mémoire.

## 📦 Compilation & Installation

Assurez-vous d'avoir [Rust](https://www.rust-lang.org/) d'installé sur votre machine.

### Linux / macOS
```bash
cargo build --release
sudo ./target/release/disklegit
```
*(Privilèges `sudo` requis pour l'accès direct aux périphériques blocs)*

### Windows
Vous pouvez compiler nativement depuis Windows, ou faire une compilation croisée depuis Linux/macOS à l'aide de `mingw-w64`.
```bash
# Ajout de la cible Windows
rustup target add x86_64-pc-windows-gnu

# Compilation
cargo build --release --target x86_64-pc-windows-gnu
```
Ensuite, lancez `disklegit.exe` dans un terminal ouvert en tant qu'**Administrateur**.

## Langue

Les messages sont en anglais par défaut, quelle que soit la langue du système. Ils suivent la langue choisie dans l'application Anubis (`L` dans le menu) ; `ANUBIS_LANG=fr` ou `ANUBIS_LANG=en` l'outrepasse le temps d'un lancement.

## ⚠️ Avertissement de sécurité

Bien que DiskLegit restaure immédiatement les blocs modifiés, une coupure brutale d'alimentation ou un retrait de la clé pendant la microseconde du test peut entraîner la corruption d'un seul bloc (4 Ko). Ce risque est infime, mais il est recommandé de ne pas utiliser l'outil sur un disque contenant des données critiques sans sauvegarde.

## 📄 Licence
Ce projet est open-source.
