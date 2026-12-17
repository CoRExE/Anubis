# Prompt — refonte UI/UX dans l'esprit « Anubis »

> Copie tout ce qui suit la ligne dans le projet à refondre, puis remplis la section **Contexte du projet**.

---

Refais l'interface de ce projet en suivant la direction artistique et l'expérience utilisateur décrites ci-dessous. Garde toutes les fonctionnalités existantes : seuls l'apparence, la navigation et les animations changent.

## Contexte du projet

- **Projet :** <nom et une phrase sur ce qu'il fait>
- **Écrans principaux :** <liste des écrans / actions clés>
- **Pile technique :** <ex. Tauri + TS, React, web…>
- **Contraintes :** <ex. mobile, souris obligatoire, accessibilité…>

## Intention

Un terminal d'intervention tout droit sorti d'un film de science-fiction (cyberpunk, Ghost in the Shell) : froid, précis, cinématographique. L'identité visuelle est **forte**, mais l'interface est **minimaliste** : elle prend le minimum de place, et chaque élément affiché sert à quelque chose. Le spectaculaire est réservé aux transitions ; au repos, l'écran est calme et lisible.

## Palette

Fond quasi noir, une couleur principale néon, une couleur d'alerte, deux couleurs d'état. Rien d'autre.

| Rôle | Valeur |
|---|---|
| Fond | `#04060a` |
| Principale (cyan néon) : cadres, sélection, touches | `#19f3ff` |
| Danger / action irréversible (magenta) | `#ff2a6d` |
| Avertissement (ambre) | `#ffb800` |
| Succès / sain (vert) | `#3dff9a` |
| Texte courant | `#bfeef5` |
| Texte secondaire / libellés | `#4f6f7c` |
| Traits de cadre | `rgba(25,243,255,.26)` |

- Halo léger sur le texte (`text-shadow` cyan à faible opacité) ; halo plus fort uniquement sur l'élément sélectionné.
- Le magenta est réservé à ce qui est dangereux ou corrompu. Il ne sert jamais à décorer.

## Typographie

- **Monospace partout** pour le texte (Share Tech Mono, repli JetBrains Mono / SF Mono / Menlo).
- **Display géométrique** (Orbitron) pour le logo et les grands titres uniquement, en capitales, avec un interlettrage large (`letter-spacing` de 0,2 à 0,3 em).
- Libellés et en-têtes de panneaux : petits (11-12 px), en capitales, très espacés, en couleur secondaire.
- Le vocabulaire est sobre et immersif : « VÉRIFICATION D'AUTHENTICITÉ », « CONTREFAÇON DÉTECTÉE », « SYSTÈME OPÉRATIONNEL ». Pas d'humour, pas de familiarité, pas d'emoji.

## Composition

- **Cadre HUD fixe** autour de l'écran : quatre équerres d'angle et quatre micro-libellés (identifiant de session, horloge, version, état du système).
- **Panneaux** : fond sombre translucide, bordure fine cyan, deux petites équerres pleines sur les coins opposés. En-tête de panneau précédé d'un `▍`.
- Paires **clé / valeur** alignées (libellé à gauche en secondaire, valeur à droite).
- Barres de progression fines, avec une piste hachurée.
- **Badges d'état** : texte en capitales dans un contour de la couleur de l'état.
- **Barre de raccourcis** en bas de chaque écran : `[touche] ACTION`, la touche en pastille cyan pleine.
- **Fond vivant mais discret** : une grille de points très pâle où quelques points s'allument au hasard, et de rares « paquets » lumineux qui traversent en ligne droite.
- Aucun logo décoratif, aucune mascotte, aucune iconographie thématique. Le logo, c'est le nom en Orbitron avec un léger glitch chromatique (calques magenta/cyan décalés par moments).

## Expérience

- **100 % clavier.** Flèches pour naviguer, `⏎` pour valider, `Échap` pour revenir, chiffres pour l'accès direct, une lettre par action contextuelle. Curseur souris masqué.
- La sélection est toujours évidente : l'élément se décale légèrement, sa bordure s'allume, un balayage lumineux le traverse.
- **Actions irréversibles** : thème magenta, puis confirmation par saisie (taper l'identifiant de la cible). Pendant une transition, `⏎` est ignorée : aucune validation à l'aveugle.
- Les refus sont expliqués sur place : l'élément tremble et un bandeau bref en donne la raison.
- Quand une action dangereuse est interdite, elle reste visible mais verrouillée (hachures magenta et motif du verrou), elle ne disparaît pas.

## Mouvement

1. **Démarrage** : un journal de chargement défile ligne par ligne (`[module] description ....... OK`, statuts colorés), avec un flux hexadécimal sur le côté et une barre de progression. Puis le logo apparaît en glitch, suivi d'une ligne « SYSTÈME OPÉRATIONNEL » au curseur clignotant. `⏎` passe l'animation.
2. **Sortie d'écran (désassemblage)** : l'écran entier se décompose. Les titres se cassent lettre par lettre, le reste du texte mot par mot ; les morceaux se corrompent en glyphes aléatoires et s'envolent en tournoyant vers l'extérieur et le bas. Les cadres se replient en une ligne horizontale, puis en un point.
3. **Entrée d'écran (assemblage)** : les cadres se déplient (point → ligne → rectangle) en cascade, et le texte se « déchiffre » de haut en bas : des caractères aléatoires se résolvent en texte final.
4. **Micro-glitchs** : une secousse brève de l'écran à chaque transition, et un léger scintillement aléatoire toutes les quelques secondes.
5. Les rafraîchissements internes (changer de sélection, d'onglet) utilisent un mini-déchiffrage, jamais la grande transition.

## Règles de performance (non négociables)

L'interface doit rester fluide sur une machine moyenne.

- N'animer **que `transform` et `opacity`**. Jamais de `filter`, `blur`, `clip-path`, `box-shadow` animés, ni de `mix-blend-mode` plein écran.
- **Borner le nombre d'éléments animés** (environ 150 au plus par transition). Au-delà, faire disparaître le reste par salves (changement de visibilité), sans objet d'animation.
- Une seule boucle `requestAnimationFrame` partagée pour le déchiffrage du texte, et une réécriture du texte limitée à environ 20 fois par seconde.
- Décor de fond pré-rendu une fois, animé à 30 images/s au plus.
- Pas de filtre cathodique ni de calque plein écran par-dessus l'interface.
- Mesurer avant et après : aucune image au-delà de 40 ms pendant une transition.

## À éviter

- Logos décoratifs, mascottes, symboles thématiques.
- Formulations comiques ou familières.
- Remplissage décoratif qui prend de la place sans informer.
- Effets coûteux (flou, filtres, fusion plein écran, scanlines en surcouche).
