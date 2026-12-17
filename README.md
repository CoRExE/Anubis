# Anubis

Terminal d'intervention disque : explorer des volumes illisibles nativement, vérifier qu'un disque ne ment pas sur sa capacité, et l'effacer proprement. Interface 100 % clavier.

## Structure

| Dossier | Rôle |
|---|---|
| `crates/anubis-legit` | Détection des disques contrefaits (ex-DiskLegit) : bibliothèque + CLI `disklegit` |
| `app/src-tauri` | Application de bureau (Tauri 2, fenêtre sans bordure) |
| `app/ui` | Interface : `index.html` + `crt.js` (filtre cathodique WebGL) |

## Lancer

```bash
cargo run -p anubis                     # l'application
cargo run -p anubis-legit               # la CLI DiskLegit (sudo pour un vrai test)
cargo run -p anubis-legit --example list_drives
```

Le dossier `app/ui` s'ouvre aussi dans un navigateur : sans Tauri, l'interface passe en mode démo.

## Clavier

`↑↓ ←→` naviguer · `⏎` valider · `Échap` retour · `1-3` accès direct au menu · `D` (menu) système réel / démo · `F2` intensité du filtre cathodique · `F11` plein écran

## État

- Réel : liste des disques, verrou du disque système (disque de l'OS et disque d'Anubis).
- Simulé : exploration, vérification d'authenticité depuis l'interface, effacement.
