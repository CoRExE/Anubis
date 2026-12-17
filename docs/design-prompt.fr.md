# Prompt — refonte UI/UX dans l'esprit « Anubis »

*[English](design-prompt.md) · Français*

> Copie tout ce qui suit la ligne dans le projet à refondre, puis remplis la section **Contexte du projet**.

---

Refais l'interface de ce projet en suivant la direction artistique et l'expérience utilisateur décrites ci-dessous. Garde toutes les fonctionnalités existantes : seuls l'apparence, la navigation et les animations changent.

## Contexte du projet

- **Projet :** <nom et une phrase sur ce qu'il fait>
- **Écrans principaux :** <liste des écrans / actions clés>
- **Pile technique :** <ex. Tauri + TS, React, web…>
- **Contraintes :** <ex. mobile, souris obligatoire, accessibilité…>

## Intention

Un terminal d'intervention tout droit sorti d'un film de science-fiction (cyberpunk, Ghost in the Shell) : froid, précis, cinématographique. L'identité visuelle est **forte**, mais l'interface est **minimaliste** : elle prend le minimum de place, et chaque élément affiché sert à quelque chose. Le spectaculaire est réservé aux transitions ; au repos, l'écran est calme et lisible. L'objectif reste fonctionnel : l'univers se sent, il ne ralentit jamais l'utilisateur.

**Fenêtre compacte et adaptative :** la fenêtre est aussi petite que possible et change de taille selon l'écran (menu ≈ 440×290, liste de volumes ≈ 860×350, travail sur disque ≈ 940×560). Elle s'agrandit seulement quand il faut montrer un disque et ses secteurs. Pas de plein écran.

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

- Halo (`text-shadow` cyan à faible opacité) sur les titres, les résultats et l'élément sélectionné seulement ; le texte courant n'en a pas.
- Le magenta est réservé à ce qui est dangereux ou corrompu. Il ne sert jamais à décorer.

## Typographie

- **Monospace partout** pour le texte (Share Tech Mono, repli JetBrains Mono / SF Mono / Menlo).
- **Display géométrique** (Orbitron) pour le logo et les grands titres uniquement, en capitales, avec un interlettrage large (`letter-spacing` de 0,2 à 0,3 em).
- Libellés et en-têtes de panneaux : petits (11-12 px), en capitales, très espacés, en couleur secondaire.
- Le vocabulaire est sobre et immersif : « VÉRIFICATION D'AUTHENTICITÉ », « CONTREFAÇON DÉTECTÉE », « SYSTÈME OPÉRATIONNEL ». Pas d'humour, pas de familiarité, pas d'emoji.

## Composition

- **HUD minimal** : une seule ligne de micro-libellés en haut (nom, nombre de volumes, mode, horloge). Pas de cadre décoratif autour de l'écran.
- **Panneaux** : fond sombre translucide, bordure fine cyan, deux petites équerres pleines sur les coins opposés. En-tête de panneau précédé d'un `▍`.
- Paires **clé / valeur** alignées (libellé à gauche en secondaire, valeur à droite).
- Barres de progression fines, avec une piste hachurée.
- **Badges d'état** : texte en capitales dans un contour de la couleur de l'état.
- **Barre de raccourcis** en bas de chaque écran : `[touche] ACTION`, la touche en pastille cyan pleine.
- **Fond vivant mais discret** : une grille de points très pâle où quelques points s'allument au hasard, et de rares « paquets » lumineux qui traversent en ligne droite.
- Aucun logo décoratif, aucune mascotte, aucune iconographie thématique. Le logo, c'est le nom en Orbitron, sans effet permanent.

## Expérience

- **100 % clavier.** Flèches pour naviguer, `⏎` pour valider, `Échap` pour revenir, chiffres pour l'accès direct, une lettre par action contextuelle. Curseur souris masqué.
- La sélection est toujours évidente : l'élément se décale légèrement, sa bordure s'allume, un balayage lumineux le traverse.
- **Actions irréversibles** : thème magenta, puis confirmation par saisie (taper l'identifiant de la cible). Pendant une transition, `⏎` est ignorée : aucune validation à l'aveugle.
- Les refus sont expliqués sur place : l'élément tremble et un bandeau bref en donne la raison.
- Quand une action dangereuse est interdite, elle reste visible mais verrouillée (hachures magenta et motif du verrou), elle ne disparaît pas.

## Mouvement

1. **Démarrage** : un journal de chargement bref (≈ 1 s) défile ligne par ligne (`[module] description ....... OK`, statuts colorés) avec une barre de progression, puis le menu. Pas d'écran-titre. `⏎` passe l'animation.
2. **Entrée d'écran (assemblage)** : les cadres se déplient (point → ligne → rectangle) en cascade, et le texte s'écrit de haut en bas : des caractères aléatoires se résolvent en texte final, de gauche à droite.
3. **Sortie d'écran** : l'entrée rembobinée, et rien d'autre. Le texte s'efface en se brouillant, de bas en haut et de droite à gauche, puis les cadres se replient en ligne puis en point. Une seule grammaire d'animation pour apparaître et disparaître : pas de morceaux qui s'envolent ni de rotations.
4. **Micro-glitch** : une secousse très brève de l'écran à chaque transition, rien en dehors.
5. Les rafraîchissements internes (changer de sélection, d'onglet) utilisent un mini-déchiffrage, jamais la grande transition.

## Règles de performance (non négociables)

L'interface doit rester fluide sur une machine moyenne.

- N'animer **que `transform` et `opacity`**. Jamais de `filter`, `blur`, `clip-path`, `box-shadow` animés, ni de `mix-blend-mode` plein écran.
- Le texte s'anime en réécrivant son contenu (pas un élément par lettre) : le nombre d'objets animés reste celui des cadres.
- Une seule boucle `requestAnimationFrame` partagée pour le déchiffrage du texte, à la fréquence de l'écran.
- Décor de fond : la partie statique est pré-rendue une fois ; les mouvements dépendent du temps écoulé, pas du nombre d'images.
- Dans un canvas, préparer les couleurs à l'avance plutôt que de construire une chaîne par case et par image.
- Pas de filtre cathodique ni de calque plein écran par-dessus l'interface.
- Transitions courtes : sortie ≈ 0,35 s, clavier actif dès l'apparition du nouvel écran, texte entièrement écrit en moins de 0,8 s.
- Mesurer avant et après, avec un compteur d'images caché (F3) : aucune image au-delà de 40 ms pendant une transition.

## À éviter

- Logos décoratifs, mascottes, symboles thématiques.
- Formulations comiques ou familières.
- Remplissage décoratif qui prend de la place sans informer.
- Effets coûteux (flou, filtres, fusion plein écran, scanlines en surcouche).
