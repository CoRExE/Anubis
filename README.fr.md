# Anubis

*[English](README.md) · Français*

Terminal d'intervention disque : explorer des volumes illisibles nativement, vérifier qu'un disque ne ment pas sur sa capacité, et l'effacer proprement. Interface 100 % clavier.

## Structure

| Dossier | Rôle |
|---|---|
| `crates/anubis-disk` | Modèle des périphériques : disques, partitions, volumes, points de montage et verrou du disque système, sur macOS, Linux et Windows |
| `crates/anubis-helper` | Accès direct aux disques avec les droits administrateur, obtenus par l'invite du système ([pourquoi et comment](docs/privileges.fr.md)) |
| `crates/anubis-i18n` | Catalogue de textes partagé par le cœur et l'interface (anglais d'abord, traduction française) |
| `crates/anubis-legit` | Détection des disques contrefaits (ex-DiskLegit) : bibliothèque + CLI `disklegit` |
| `app/src-tauri` | Application de bureau (Tauri 2, fenêtre sans bordure) |
| `app/ui` | Interface (`index.html`) |

## Lancer

```bash
cargo run -p anubis                     # l'application, sur les disques de cette machine
cargo run -p anubis -- --demo           # l'application sur des disques simulés, pour développer l'interface
cargo run -p anubis-legit               # la CLI DiskLegit (sudo pour un vrai test)
cargo run -p anubis-disk --example list_disks   # disques, partitions et points de montage
cargo run -p anubis-helper --example raw_block -- read <disque>   # accès direct via l'invite du système
```

L'interface s'ouvre aussi dans un navigateur, en mode démo : servez la racine du dépôt (`python3 -m http.server`) puis ouvrez `/app/ui/` (`?lang=fr` pour forcer le français). Les textes viennent de `crates/anubis-i18n/locales`.

## Clavier

`↑↓ ←→` naviguer · `⏎` valider · `Échap` retour · `1-3` accès direct au menu · `R` (listes de disques) actualiser · `L` (menu) langue · `F3` compteur d'images

## Langue

Anglais par défaut, quelle que soit la langue du système. `L` dans le menu passe en français ; le choix est enregistré dans `<dossier de config>/anubis/language` (`~/Library/Application Support` sur macOS, `%APPDATA%` sur Windows, `~/.config` sur Linux) et vaut aussi pour la CLI. `ANUBIS_LANG=fr` ou `ANUBIS_LANG=en` l'outrepasse le temps d'un lancement. Dans la démo navigateur, le choix est gardé par le navigateur.

## État

- Réel : liste des disques avec partitions, systèmes de fichiers et points de montage, et verrou du disque système (disque de l'OS et disque d'Anubis, toutes partitions comprises). L'interface affiche chaque disque avec le nom de ses volumes, son modèle, son système de fichiers principal, son occupation et sa prise en charge par le système.
- Réel : droits administrateur, demandés par l'invite du système la première fois qu'un disque de cette machine a besoin d'un accès direct, une fois par session.
- Réel : vérification d'authenticité depuis l'interface, avec la progression en direct et la capacité réelle d'un disque contrefait. Elle ne peut pas encore être annulée.
- Simulé : exploration, effacement. Ces actions ne tournent que sur les disques simulés (`--demo` ou navigateur) et refusent un disque de cette machine.
