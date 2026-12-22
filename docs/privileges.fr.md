# Droits administrateur pour l'accès direct aux disques

*[English](privileges.md) · Français*

Lire ou écrire directement sur un disque (`/dev/rdisk4`, `/dev/sdb`, `\\.\PhysicalDrive1`) demande les droits root ou Administrateur. L'exploration, la vérification d'authenticité et l'effacement en ont besoin ; afficher la liste des disques, non.

## Décision

L'interface tourne avec les droits de l'utilisateur. La première fois qu'elle a besoin d'un accès direct, Anubis relance **son propre exécutable en mode helper** (`--anubis-helper`) avec les droits administrateur, via l'invite du système :

| Plateforme | Invite |
|---|---|
| macOS | `osascript … with administrator privileges` : la fenêtre de mot de passe du système, avec la raison donnée par Anubis |
| Linux | `pkexec` : la fenêtre polkit du bureau |
| Windows | `ShellExecuteEx` avec `runas` : l'invite UAC |

Si Anubis tourne déjà en root, il lance le helper sans invite.

Le helper se connecte à Anubis, se présente, puis répond aux requêtes (`crates/anubis-helper/src/protocol.rs`) jusqu'à ce qu'Anubis ferme le canal ou quitte. **Une seule invite par session.**

La CLI DiskLegit ne change pas : elle se lance avec `sudo` ou en administrateur.

## Le canal

- **Anubis écoute, le helper se connecte.** Le helper n'obéit qu'au point de connexion qu'on lui a donné.
  - Unix : un socket dans un dossier neuf lisible par l'utilisateur seul (`0700`).
  - Windows : un pipe nommé créé comme première et unique instance d'un nom aléatoire, qui refuse les clients distants.
- **Le helper prouve qu'il est bien le processus lancé par Anubis** : son premier message contient un jeton aléatoire (tiré de la source aléatoire sûre du système) qu'Anubis lui a passé en argument.
- **Les messages** sont un document JSON par ligne, avec une version de protocole vérifiée à la connexion.

## Ce que le helper accepte

Quoi qu'on lui demande, le helper :
- n'atteint que **des disques entiers listés par `anubis-disk`**, jamais une partition ni un autre fichier ;
- **n'écrit jamais sur un disque système** (le disque de l'OS ou d'Anubis), vérifié une seconde fois de son côté ;
- ne lit et n'écrit que des blocs de 4 Kio alignés, 1 Mio au plus par requête ;
- ouvre le disque en lecture seule pour lire : ni verrouillage, ni démontage.

Les écritures passent par `anubis-legit`. La première écriture sur un disque démonte tous ses volumes (sous Windows, les verrouille et les démonte) ; le disque reste ensuite ouvert pour les écritures suivantes, et ses volumes sont remontés sur `release` ou à la fin de la session. Un volume utilisé, tenu ouvert par un programme, arrête l'écriture avec un message qui le nomme : rien n'est écrit.

La vérification d'authenticité tourne entièrement dans le helper (`check`), qui transmet sa progression. Il garde les blocs d'origine en mémoire et les réécrit à la fin : une fois lancée, elle **va jusqu'à la restauration du disque**, même si Anubis est fermé ou son terminal interrompu. Une seule vérification à la fois peut tourner sur un disque, même entre deux lancements d'Anubis : une seconde prendrait les données de test de la première pour les données d'origine. Une coupure de courant ou un disque débranché peut toujours laisser des données de test.

## Options étudiées

| Option | Retenue ? | Pourquoi |
|---|---|---|
| Toute l'appli en administrateur | Non | La vue web tournerait en root, ce que macOS déconseille et que beaucoup de bureaux Linux (Wayland) refusent ; l'invite viendrait même pour simplement regarder. |
| **Helper lancé à la demande** | **Oui** | Partie privilégiée réduite, même modèle sur les trois plateformes, ni signature ni installation, et les opérations longues (vérification d'authenticité, effacement) peuvent se terminer dans le helper même si l'interface plante. |
| Service système installé (`SMAppService`, systemd, service Windows) | Plus tard | Plus d'invite après l'installation, mais exige une signature Apple Developer ID et la notarisation sous macOS, garde un service root actif en permanence, et c'est le plus lourd à maintenir. Le protocole resterait le même. |
| Ouvrir un disque à la fois (`authopen` sous macOS, udisks2 sous Linux) | Non | Pas d'équivalent sous Windows, et une invite à chaque opération. |

## Compromis

- **Le même exécutable plutôt qu'un binaire séparé.** Rien de plus à livrer, et le helper est toujours à la version de l'interface. En mode helper, le programme ne démarre jamais la fenêtre ni la vue web ; le code privilégié est `anubis-helper`. Un binaire séparé reste possible : seul le lancement changerait.
- **Le jeton est visible** par les processus de l'utilisateur, dans la ligne de commande. Il empêche qu'un autre processus prenne la place du helper par erreur, pas un logiciel malveillant tournant sous l'utilisateur, qui pourrait de toute façon afficher la même invite.
- **macOS affiche une fenêtre générique** (« osascript veut apporter des modifications ») avec la raison donnée par Anubis, tant que l'appli n'est pas signée.
- **macOS demande aussi l'« Accès complet au disque » pour Anubis**, pour tous les disques, externes compris : les droits administrateur seuls donnent `Operation not permitted`. Lancé par `osascript`, le helper n'appartient à aucune app : macOS vérifie le programme du helper lui-même, qui est celui d'Anubis. L'utilisateur autorise Anubis une fois dans Réglages Système ▸ Confidentialité et sécurité ▸ Accès complet au disque ; quand l'accès manque, le helper renvoie `disk_access`, et l'interface dit quoi faire et ouvre ce réglage. macOS ne demande jamais cet accès de lui-même.
  - Avec `sudo`, le helper appartient au terminal : ça marche si le terminal a l'Accès complet au disque.
  - Sans signature stable, une nouvelle version d'Anubis peut perdre l'accès et devoir le recevoir à nouveau.
- **Linux a besoin de polkit** et d'un agent polkit, présents dans les environnements de bureau. Sans eux, l'interface indique que les droits administrateur sont indisponibles.
