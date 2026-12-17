# Prompt — a UI/UX redesign in the spirit of "Anubis"

*English · [Français](design-prompt.fr.md)*

> Copy everything below the line into the project to redesign, then fill in the **Project context** section.

---

Redo this project's interface following the art direction and user experience described below. Keep every existing feature: only the look, the navigation and the animations change.

## Project context

- **Project:** <name and one sentence on what it does>
- **Main screens:** <list of screens / key actions>
- **Tech stack:** <e.g. Tauri + TS, React, web…>
- **Constraints:** <e.g. mobile, mouse required, accessibility…>

## Intent

An intervention terminal straight out of a science-fiction film (cyberpunk, Ghost in the Shell): cold, precise, cinematic. The visual identity is **strong**, but the interface is **minimalist**: it takes as little room as it can, and everything on screen serves a purpose. The spectacle is kept for transitions; at rest the screen is calm and readable. The goal stays functional: you feel the world, and it never slows the user down.

**Compact, adaptive window:** the window is as small as possible and changes size with the screen (menu ≈ 440×290, volume list ≈ 860×350, disk work ≈ 940×560). It grows only when it has to show a disk and its sectors. No full screen.

## Palette

A near-black background, one neon main colour, one alert colour, two status colours. Nothing else.

| Role | Value |
|---|---|
| Background | `#04060a` |
| Main (neon cyan): frames, selection, keys | `#19f3ff` |
| Danger / irreversible action (magenta) | `#ff2a6d` |
| Warning (amber) | `#ffb800` |
| Success / healthy (green) | `#3dff9a` |
| Body text | `#bfeef5` |
| Secondary text / labels | `#4f6f7c` |
| Frame lines | `rgba(25,243,255,.26)` |

- A glow (low-opacity cyan `text-shadow`) on titles, results and the selected item only; body text has none.
- Magenta is kept for what is dangerous or corrupted. It is never decoration.

## Typography

- **Monospace everywhere** for text (Share Tech Mono, falling back to JetBrains Mono / SF Mono / Menlo).
- **Geometric display face** (Orbitron) for the logo and large titles only, in capitals, widely tracked (`letter-spacing` of 0.2 to 0.3 em).
- Labels and panel headers: small (11–12 px), capitals, widely spaced, in the secondary colour.
- The wording is sober and immersive: "AUTHENTICITY CHECK", "COUNTERFEIT DETECTED", "SYSTEM OPERATIONAL". No humour, no familiarity, no emoji.

## Composition

- **Minimal HUD:** a single line of micro-labels at the top (name, volume count, mode, clock). No decorative frame around the screen.
- **Panels:** a dark translucent background, a thin cyan border, two small solid brackets on opposite corners. Panel headers start with a `▍`.
- Aligned **key / value** pairs (label on the left in the secondary colour, value on the right).
- Thin progress bars on a hatched track.
- **Status badges:** capitals inside an outline of the status colour.
- A **shortcut bar** at the bottom of every screen: `[key] ACTION`, the key as a solid cyan chip.
- **A living but discreet background:** a very faint dot grid where a few dots light up at random, and rare light "packets" crossing in a straight line.
- No decorative logo, no mascot, no thematic iconography. The logo is the name in Orbitron, with no permanent effect.

## Experience

- **Keyboard only.** Arrows to navigate, `⏎` to confirm, `Esc` to go back, digits for shortcuts, one letter per contextual action. The mouse cursor is hidden.
- The selection is always obvious: the item shifts slightly, its border lights up, a light sweep crosses it.
- **Irreversible actions:** magenta theme, then confirmation by typing (type the target's identifier). During a transition `⏎` is ignored: no blind confirmation.
- Refusals are explained on the spot: the item shakes and a short banner gives the reason.
- When a dangerous action is forbidden, it stays visible but locked (magenta hatching and the lock reason); it does not disappear.

## Motion

1. **Start-up:** a short loading log (≈ 1 s) scrolls line by line (`[module] description ....... OK`, coloured statuses) with a progress bar, then the menu. No title screen. `⏎` skips the animation.
2. **Screen entry (assembly):** frames unfold (point → line → rectangle) in a cascade, and the text writes itself top to bottom: random characters resolve into the final text, left to right.
3. **Screen exit:** the entry rewound, and nothing else. The text scrambles away bottom to top and right to left, then the frames fold into a line, then a point. One animation grammar to appear and disappear: no flying pieces, no rotations.
4. **Micro-glitch:** a very short shake of the screen on each transition, nothing outside them.
5. Internal refreshes (changing the selection or a tab) use a mini scramble, never the full transition.

## Performance rules (non-negotiable)

The interface must stay smooth on an average machine.

- Animate **only `transform` and `opacity`**. Never animate `filter`, `blur`, `clip-path` or `box-shadow`, and no full-screen `mix-blend-mode`.
- Text animates by rewriting its content (not one element per letter): the number of animated objects stays the number of frames.
- A single shared `requestAnimationFrame` loop for the text scramble, at the display rate.
- Background: the static part is pre-rendered once; motion depends on elapsed time, not on the frame count.
- In a canvas, prepare colours in advance rather than building a string per cell and per frame.
- No CRT filter and no full-screen layer over the interface.
- Short transitions: exit ≈ 0.35 s, keyboard live as soon as the new screen appears, text fully written in under 0.8 s.
- Measure before and after, with a hidden frame counter (F3): no frame over 40 ms during a transition.

## Avoid

- Decorative logos, mascots, thematic symbols.
- Comic or familiar wording.
- Decorative filler that takes room without informing.
- Costly effects (blur, filters, full-screen blending, overlay scanlines).
